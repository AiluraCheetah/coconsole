use std::any::TypeId;
use std::sync::{Arc, OnceLock};

use crate::binding;
use crate::graph;
use crate::singleton_slot::{SingletonSlot, resolve_singleton_cached};
use crate::wait_edges::{Coordinator, ResolutionDepthGuard};
use crate::{
    ConstructorMode, DependencyRequest, ErasedInvokeError, ServiceDescriptor, ServiceIdentity,
    ServiceLifetime, ServiceRegistrationError, erased_error::ErasedConstructorError,
};

pub(crate) type ErasedInstance = SingletonSlot;
pub(crate) type CheckedService<'a, T, I> = (&'a ServiceDescriptor<T, I>, &'a ErasedInstance);

/// Canonical metadata shared by every frozen descriptor.
pub trait ServiceDescriptorMetadata: 'static + Send + Sync {
    /// Erase to `Any` for typed resolution.
    fn as_any(&self) -> &dyn core::any::Any;
    /// Type identity of the declared service or trait view.
    fn type_id(&self) -> TypeId;
    /// Declared lifetime.
    fn lifetime(&self) -> ServiceLifetime;
    /// Declared constructor mode.
    fn constructor_mode(&self) -> ConstructorMode;
    /// Ordered dependency requests as declared.
    fn dependencies(&self) -> &'static [DependencyRequest];
    /// Whether the entry was produced by a service declaration macro.
    fn generated(&self) -> bool;
    /// Generated bindings published by this entry.
    fn bindings(&self) -> &'static [binding::GeneratedBinding];
    /// Concrete service targeted by a generated binding.
    fn binding_target(&self) -> Option<&'static str> {
        None
    }

    /// Invoke the synchronous constructor erased, boxing its value or error.
    ///
    /// Generated synchronous descriptors override this with their emitted
    /// invoker. Descriptors without one report
    /// [`ErasedInvokeError::Unsupported`]; typed resolution is unaffected.
    fn invoke_erased(
        &self,
        _services: &FrozenServices,
    ) -> Result<Box<dyn core::any::Any>, ErasedInvokeError> {
        Err(ErasedInvokeError::Unsupported)
    }

    /// Whether this descriptor carries an erased invoker.
    ///
    /// Erased singleton resolution checks this before consulting the shared
    /// cache slot, so support does not depend on whether the typed path
    /// already populated the cache.
    fn supports_erased_invoker(&self) -> bool {
        false
    }
}

/// Kind of a frozen registry entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum EntryKind {
    /// A concrete service declaration.
    Service,
    /// A generated trait or alias view onto a concrete service.
    Binding,
}

pub(crate) struct Entry {
    pub(crate) name: &'static str,
    pub(crate) payload: EntryPayload,
}

pub(crate) enum EntryPayload {
    Service {
        metadata: Box<dyn ServiceDescriptorMetadata>,
        singleton: ErasedInstance,
    },
    Binding {
        binding: &'static binding::GeneratedBinding,
        resolve: Box<dyn core::any::Any + Send + Sync>,
    },
}

impl EntryPayload {
    pub(crate) fn metadata(&self) -> &dyn ServiceDescriptorMetadata {
        match self {
            Self::Service { metadata, .. } => metadata.as_ref(),
            Self::Binding { binding, .. } => *binding,
        }
    }

    pub(crate) fn service(&self) -> Option<&ErasedInstance> {
        match self {
            Self::Service { singleton, .. } => Some(singleton),
            Self::Binding { .. } => None,
        }
    }
}

impl core::fmt::Debug for Entry {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("Entry")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Mutable composition of generated service declarations.
///
/// Register generated descriptors, then [`freeze`](Self::freeze) into a
/// [`FrozenServices`] registry before execution. Registration validates the
/// generated path and rejects duplicate keys; it never constructs a service.
#[derive(Default)]
pub struct Services {
    pub(crate) entries: Vec<Entry>,
}

impl core::fmt::Debug for Services {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("Services")
            .field("names", &self.names())
            .finish()
    }
}

impl Services {
    /// Creates an empty service composition.
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Registers one declaration without constructing its service.
    pub fn register<T: ?Sized + 'static, I: 'static + Send + Sync>(
        &mut self,
        service: ServiceDescriptor<T, I>,
    ) -> Result<(), ServiceRegistrationError> {
        let name = service.identity().name();
        if !service.generated {
            return Err(ServiceRegistrationError::NotGenerated { name });
        }
        let bindings = service.bindings();
        let names = core::iter::once(name).chain(bindings.iter().map(|binding| binding.name));
        if let Some(name) = names.clone().enumerate().find_map(|(index, name)| {
            (self.contains(name) || names.clone().take(index).any(|earlier| earlier == name))
                .then_some(name)
        }) {
            return Err(ServiceRegistrationError::Duplicate { name });
        }
        self.entries.push(Entry {
            name,
            payload: EntryPayload::Service {
                metadata: Box::new(service),
                singleton: SingletonSlot::new(),
            },
        });
        self.entries
            .extend(bindings.iter().map(binding::GeneratedBinding::entry));
        Ok(())
    }

    /// Number of registered keys, including trait bindings.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no service keys have been registered.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether the given service or trait key is registered.
    pub fn contains(&self, name: &str) -> bool {
        self.entries.iter().any(|entry| entry.name == name)
    }

    /// Explicitly replaces an already registered generated descriptor before freeze.
    ///
    /// This is the sole replacement entry point. The descriptor's key must
    /// name a concrete service: a generated trait binding is a view onto its
    /// concrete service, not a replacement target, so naming a binding key
    /// fails with [`ServiceRegistrationError::Binding`]; replace the concrete
    /// service instead and carry the desired bindings on the replacement.
    /// Replacing a missing key fails with
    /// [`ServiceRegistrationError::Missing`]. Ordinary duplicate registration
    /// remains rejected by [`Self::register`].
    ///
    /// The candidate's keys are validated against the registry that remains
    /// after the old declaration is removed, and every check runs before the
    /// registry changes: a rejected replacement leaves the original
    /// registration untouched. A successful replacement removes the whole
    /// old declaration, including its generated trait bindings, and registers
    /// the replacement with a fresh singleton cache.
    ///
    /// Freeze consumes this composition, so replacement after freeze is not
    /// expressible:
    ///
    /// ```compile_fail,E0599
    /// use coconsole_container::{ConstructorMode, ServiceDescriptor, ServiceIdentity, ServiceLifetime, Services};
    ///
    /// struct App;
    /// fn build() -> App { App }
    ///
    /// let mut services = Services::new();
    /// services.register(ServiceDescriptor::generated(
    ///     ServiceIdentity::<App>::new("app"),
    ///     ServiceLifetime::Transient,
    ///     ConstructorMode::Sync,
    ///     &[],
    ///     build as fn() -> App,
    /// )).unwrap();
    /// let mut registry = services.freeze();
    /// registry.replace(ServiceDescriptor::generated(
    ///     ServiceIdentity::<App>::new("app"),
    ///     ServiceLifetime::Transient,
    ///     ConstructorMode::Sync,
    ///     &[],
    ///     build as fn() -> App,
    /// )).unwrap();
    /// ```
    pub fn replace<T: ?Sized + 'static, I: 'static + Send + Sync>(
        &mut self,
        service: ServiceDescriptor<T, I>,
    ) -> Result<(), ServiceRegistrationError> {
        let name = service.identity().name();
        if !service.generated {
            return Err(ServiceRegistrationError::NotGenerated { name });
        }
        let Some(existing) = self.entries.iter().find(|entry| entry.name == name) else {
            return Err(ServiceRegistrationError::Missing { name });
        };
        let EntryPayload::Service { metadata, .. } = &existing.payload else {
            return Err(ServiceRegistrationError::Binding { name });
        };

        // Collect the names owned by the currently registered declaration,
        // including its generated trait bindings, so replacement removes the
        // whole old declaration rather than leaving stale views behind.
        let old_names: Vec<&'static str> = core::iter::once(name)
            .chain(metadata.bindings().iter().map(|binding| binding.name))
            .collect();

        // Validate the candidate's keys against the entries that remain:
        // no key may repeat within the candidate, and no key may collide
        // with a surviving entry. Names owned by the old declaration are
        // being replaced, so reusing them is fine -- once.
        let mut seen: Vec<&'static str> = Vec::new();
        for new_name in core::iter::once(name).chain(service.bindings().iter().map(|b| b.name)) {
            if seen.contains(&new_name) {
                return Err(ServiceRegistrationError::Duplicate { name: new_name });
            }
            seen.push(new_name);
            if !old_names.contains(&new_name) && self.contains(new_name) {
                return Err(ServiceRegistrationError::Duplicate { name: new_name });
            }
        }

        // Every check passed before this point; only now does the registry
        // change, so a rejected replacement is atomic.
        self.entries
            .retain(|entry| !old_names.contains(&entry.name));

        let bindings = service.bindings();
        self.entries.push(Entry {
            name,
            payload: EntryPayload::Service {
                metadata: Box::new(service),
                singleton: SingletonSlot::new(),
            },
        });
        self.entries
            .extend(bindings.iter().map(binding::GeneratedBinding::entry));
        Ok(())
    }

    /// Consumes this composition and seals it as an immutable registry.
    ///
    /// The frozen registry preserves the registered descriptors and exposes
    /// sealed lookups without mutating the composition state or constructing
    /// any service.
    #[must_use]
    pub fn freeze(self) -> FrozenServices {
        FrozenServices {
            entries: self.entries,
            graph_validation: OnceLock::new(),
            coordinator: Coordinator::new(),
        }
    }

    pub(crate) fn names(&self) -> Vec<&'static str> {
        self.entries.iter().map(|entry| entry.name).collect()
    }
}

/// Error returned when a service cannot be resolved through the frozen registry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResolveError<E> {
    /// No declaration with this name is registered.
    Missing { name: &'static str },
    /// The stored descriptor does not match the requested service/invocation.
    TypeMismatch { name: &'static str },
    /// The service lifetime does not match the requested resolution.
    LifetimeMismatch {
        name: &'static str,
        found: ServiceLifetime,
    },
    /// The service constructor is not synchronous.
    ModeMismatch {
        name: &'static str,
        found: ConstructorMode,
    },
    /// The declared dependency graph is invalid.
    Graph { error: graph::DependencyGraphError },
    /// A dependency of the requested service failed to resolve.
    ///
    /// Typed and erased resolution both produce this variant: the carried
    /// error is the dependency's resolution failure, kept distinct from
    /// errors returned by the requested constructor itself.
    Dependency(E),
    /// The constructor ran and returned an error; no fallback instance exists.
    Constructor(E),
    /// A caller waiting on an in-progress singleton attempt was cancelled
    /// before the attempt published. Cancellation is per-waiter: it releases
    /// only that waiter's registration, never the active owner's lease, and
    /// the attempt may still publish for later resolutions. The synchronous
    /// API exposes no waiter-cancellation trigger yet; this variant is
    /// produced by the slot plumbing staged for the async execution boundary.
    Cancelled { name: &'static str },
}

impl<E> ResolveError<E> {
    /// Map only the constructor/dependency payload, leaving the
    /// resolution variant (and its name) unchanged.
    #[doc(hidden)]
    pub fn map_constructor<F>(self, map: impl FnOnce(E) -> F) -> ResolveError<F> {
        match self {
            Self::Missing { name } => ResolveError::Missing { name },
            Self::TypeMismatch { name } => ResolveError::TypeMismatch { name },
            Self::LifetimeMismatch { name, found } => {
                ResolveError::LifetimeMismatch { name, found }
            }
            Self::ModeMismatch { name, found } => ResolveError::ModeMismatch { name, found },
            Self::Graph { error } => ResolveError::Graph { error },
            Self::Dependency(error) => ResolveError::Dependency(map(error)),
            Self::Constructor(error) => ResolveError::Constructor(map(error)),
            Self::Cancelled { name } => ResolveError::Cancelled { name },
        }
    }
}

impl<E: core::fmt::Display> core::fmt::Display for ResolveError<E> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Missing { name } => write!(formatter, "service '{name}' is not registered"),
            Self::TypeMismatch { name } => {
                write!(
                    formatter,
                    "service '{name}' does not match the requested type"
                )
            }
            Self::LifetimeMismatch { name, found } => write!(
                formatter,
                "service '{name}' has lifetime {found:?}, which does not match the requested resolution"
            ),
            Self::ModeMismatch { name, found } => write!(
                formatter,
                "service '{name}' has constructor mode {found:?}, not sync"
            ),
            Self::Graph { error } => {
                write!(formatter, "invalid declared dependency graph: {error}")
            }
            Self::Dependency(error) => write!(formatter, "{error}"),
            Self::Constructor(error) => write!(formatter, "service constructor failed: {error}"),
            Self::Cancelled { name } => write!(
                formatter,
                "service '{name}' resolution was cancelled while waiting for initialization"
            ),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for ResolveError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Dependency(error) | Self::Constructor(error) => Some(error),
            _ => None,
        }
    }
}

/// Calls a synchronous constructor and returns its owned output.
///
/// The trait is implemented for infallible (`fn() -> T`) and fallible
/// (`fn() -> Result<T, E>`) function pointers, with or without a registry
/// parameter, and for [`crate::TypedServiceInvoker`] emitted for dependent
/// constructors. It is a resolution mechanism, not a registration or
/// manual-factory API.
pub trait SyncTransientConstructor<T> {
    /// The constructor failure type.
    type Error;

    /// Invokes the constructor, resolving declared dependencies through `services`.
    fn call(&self, services: &FrozenServices) -> Result<T, Self::Error>;

    /// Maps an invocation failure to the resolution error reported to callers.
    ///
    /// The default mapping preserves the failure as
    /// [`ResolveError::Constructor`]; generated dependent invocations
    /// override it so dependency failures stay
    /// [`ResolveError::Dependency`], matching erased resolution.
    fn into_resolve_error(error: Self::Error) -> ResolveError<Self::Error> {
        ResolveError::Constructor(error)
    }
}

impl<T> SyncTransientConstructor<T> for fn() -> T {
    type Error = core::convert::Infallible;

    fn call(&self, _services: &FrozenServices) -> Result<T, Self::Error> {
        Ok((*self)())
    }
}

impl<T, E> SyncTransientConstructor<T> for fn() -> Result<T, E> {
    type Error = E;

    fn call(&self, _services: &FrozenServices) -> Result<T, Self::Error> {
        (*self)()
    }
}

impl<T> SyncTransientConstructor<T> for fn(&FrozenServices) -> T {
    type Error = core::convert::Infallible;

    fn call(&self, services: &FrozenServices) -> Result<T, Self::Error> {
        Ok((*self)(services))
    }
}

impl<T, E> SyncTransientConstructor<T> for fn(&FrozenServices) -> Result<T, E> {
    type Error = E;

    fn call(&self, services: &FrozenServices) -> Result<T, Self::Error> {
        (*self)(services)
    }
}

/// Immutable service registry produced by [`Services::freeze`].
///
/// Sealed lookups return the same registered descriptors. This type has no
/// mutating registration path; execution starts only from a frozen registry.
///
/// ```compile_fail,E0599
/// use coconsole_container::{ConstructorMode, ServiceDescriptor, ServiceIdentity, ServiceLifetime, Services};
///
/// struct App;
/// fn build() -> App { App }
///
/// let mut services = Services::new();
/// services.register(ServiceDescriptor::generated(
///     ServiceIdentity::<App>::new("app"),
///     ServiceLifetime::Transient,
///     ConstructorMode::Sync,
///     &[],
///     build as fn() -> App,
/// )).unwrap();
/// let mut registry = services.freeze();
/// registry.register(ServiceDescriptor::generated(
///     ServiceIdentity::<App>::new("other"),
///     ServiceLifetime::Transient,
///     ConstructorMode::Sync,
///     &[],
///     build as fn() -> App,
/// )).unwrap();
/// ```
pub struct FrozenServices {
    pub(crate) entries: Vec<Entry>,
    pub(crate) graph_validation: OnceLock<Result<(), graph::DependencyGraphError>>,
    /// Wait-for graph shared by every singleton resolution in this registry.
    pub(crate) coordinator: Coordinator,
}

impl core::fmt::Debug for FrozenServices {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("FrozenServices")
            .field("names", &self.names())
            .finish()
    }
}

impl FrozenServices {
    /// Number of registered keys, including trait bindings.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no service keys are registered.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether the given service or trait key is registered.
    pub fn contains(&self, name: &str) -> bool {
        self.entries.iter().any(|entry| entry.name == name)
    }

    /// Returns the registered descriptor for `identity`, if present.
    ///
    /// Trait views do not have standalone constructor descriptors.
    /// The returned descriptor is the same descriptor that was registered;
    /// lookup does not construct the service.
    pub fn descriptor<T: ?Sized + 'static, I: 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Option<&ServiceDescriptor<T, I>> {
        let payload = self
            .lookup::<core::convert::Infallible>(identity.name())
            .ok()?;
        let metadata = payload.metadata();
        metadata.as_any().downcast_ref()
    }

    pub(crate) fn lookup<E>(&self, name: &'static str) -> Result<&EntryPayload, ResolveError<E>> {
        self.entries
            .iter()
            .find(|entry| entry.name == name)
            .map(|entry| &entry.payload)
            .ok_or(ResolveError::Missing { name })
    }

    pub(crate) fn checked_sync<T: 'static, I: SyncTransientConstructor<T> + 'static>(
        &self,
        identity: ServiceIdentity<T>,
        lifetime: ServiceLifetime,
    ) -> Result<CheckedService<'_, T, I>, ResolveError<I::Error>> {
        let name = identity.name();
        let payload = self.lookup(name)?;
        let metadata = payload.metadata();
        let descriptor = metadata
            .as_any()
            .downcast_ref::<ServiceDescriptor<T, I>>()
            .ok_or(ResolveError::TypeMismatch { name })?;
        let cache = payload
            .service()
            .ok_or(ResolveError::TypeMismatch { name })?;
        if descriptor.lifetime() != lifetime {
            return Err(ResolveError::LifetimeMismatch {
                name,
                found: descriptor.lifetime(),
            });
        }
        if descriptor.constructor_mode() != ConstructorMode::Sync {
            return Err(ResolveError::ModeMismatch {
                name,
                found: descriptor.constructor_mode(),
            });
        }
        Ok((descriptor, cache))
    }

    /// Resolves a synchronous transient service, constructing a new owned `T`.
    ///
    /// Each call invokes the constructor and returns a separately constructed
    /// value; no instance is cached or reused. Dependencies declared by the
    /// descriptor remain in declared order in the invocation contract.
    ///
    /// # Errors
    ///
    /// Returns [`ResolveError`] when the service is missing, the stored
    /// descriptor does not match the requested service/invocation, the
    /// descriptor is not a synchronous transient, or the constructor returns
    /// an error.
    pub fn resolve_transient<T: 'static, I: SyncTransientConstructor<T> + 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<T, ResolveError<I::Error>> {
        // Bound reentrant resolution before any deeper work (issue #233):
        // a constructor that resolves itself without a declared dependency
        // is invisible to static validation and would otherwise overflow
        // the stack.
        let depth_guard = ResolutionDepthGuard::enter().ok_or_else(|| ResolveError::Graph {
            error: graph::DependencyGraphError::Cycle {
                path: vec![identity.name()],
            },
        })?;
        let _depth_guard = depth_guard;
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let (descriptor, _) = self.checked_sync::<T, I>(identity, ServiceLifetime::Transient)?;
        descriptor
            .invocation()
            .as_inner()
            .call(self)
            .map_err(I::into_resolve_error)
    }

    /// Resolves a synchronous singleton service, returning a shared `Arc<T>`.
    ///
    /// The constructor runs lazily on the first successful resolution. Later
    /// calls return cloned handles to the same instance; no value is cloned and
    /// ownership of the singleton is not transferred. Separate frozen registries
    /// keep separate instances. A constructor failure is returned to the caller
    /// with its source error and releases only that attempt's initialization
    /// state: the failure is never cached, no fallback instance is stored, and
    /// a later resolution makes a fresh attempt that may publish the one
    /// shared success. Callers waiting on an in-progress attempt wake when it
    /// fails and one of them may make the next attempt; there is no automatic
    /// retry or backoff beyond a caller's own resolution. Cross-task waits are
    /// tracked in a wait-for graph: a wait that would close a cycle returns
    /// [`DependencyGraphError::Cycle`] to the waiter that closes it instead of
    /// deadlocking, and a wait between different frozen registries is not
    /// covered by that detection. Cancellation is
    /// ownership-aware on the same terms: a constructor that reports
    /// cooperative cancellation as its own error, or an attempt interrupted
    /// by a panic, releases only that attempt's lease as it returns or
    /// unwinds, so a later attempt may publish; running synchronous
    /// constructor code is never preempted. A waiter cancelled while an
    /// attempt is in progress releases only its own wait registration and
    /// never steals the active lease; the synchronous API exposes no
    /// waiter-cancellation trigger yet (that plumbing is staged for the
    /// async execution boundary), and async future-drop correctness is not
    /// claimed for a boundary that is not integrated.
    ///
    /// # Errors
    ///
    /// Returns [`ResolveError`] when the service is missing, the stored
    /// descriptor does not match the requested service/invocation, the
    /// descriptor is not a synchronous singleton, the constructor returns
    /// an error, or a waiting caller is cancelled through the internal
    /// waiter plumbing ([`ResolveError::Cancelled`]).
    pub fn resolve_singleton<T: 'static + Send + Sync, I: SyncTransientConstructor<T> + 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Arc<T>, ResolveError<I::Error>> {
        // Depth guard precedes the cache path (issue #233): a cached
        // singleton answers at depth zero, while construction reentry is
        // bounded by the same counter as transients.
        let depth_guard = ResolutionDepthGuard::enter().ok_or_else(|| ResolveError::Graph {
            error: graph::DependencyGraphError::Cycle {
                path: vec![identity.name()],
            },
        })?;
        let _depth_guard = depth_guard;
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let (descriptor, cache) =
            self.checked_sync::<T, I>(identity, ServiceLifetime::Singleton)?;
        resolve_singleton_cached(&self.coordinator, identity.name(), cache, move || {
            let construction_guard =
                ResolutionDepthGuard::enter().ok_or_else(|| ResolveError::Graph {
                    error: graph::DependencyGraphError::Cycle {
                        path: vec![identity.name()],
                    },
                })?;
            let _construction_guard = construction_guard;
            descriptor
                .invocation()
                .as_inner()
                .call(self)
                .map_err(I::into_resolve_error)
        })
    }

    /// Resolve a synchronous transient without naming its invocation shape.
    ///
    /// The descriptor must carry a generated erased invoker; descriptors
    /// without one report [`ResolveError::TypeMismatch`]. Lifetime, mode,
    /// graph, and constructor-failure semantics match
    /// [`resolve_transient`](Self::resolve_transient), with the constructor
    /// error erased into [`ErasedConstructorError`].
    pub fn resolve_transient_erased<T: 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<T, ResolveError<ErasedConstructorError>> {
        // Same reentrancy bound as the typed path (issue #233).
        let depth_guard = ResolutionDepthGuard::enter().ok_or_else(|| ResolveError::Graph {
            error: graph::DependencyGraphError::Cycle {
                path: vec![identity.name()],
            },
        })?;
        let _depth_guard = depth_guard;
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let (metadata, _) = self.erased_entry(identity, ServiceLifetime::Transient)?;
        invoke_erased_value(metadata, self, identity.name())
    }

    /// Resolve a synchronous singleton without naming its invocation shape.
    ///
    /// Shares the same lazy cache, coordination, and retry semantics as
    /// [`resolve_singleton`](Self::resolve_singleton): typed and erased
    /// resolutions of one registry observe one successful instance.
    pub fn resolve_singleton_erased<T: 'static + Send + Sync>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Arc<T>, ResolveError<ErasedConstructorError>> {
        // Same reentrancy bound as the typed paths (issue #233).
        let depth_guard = ResolutionDepthGuard::enter().ok_or_else(|| ResolveError::Graph {
            error: graph::DependencyGraphError::Cycle {
                path: vec![identity.name()],
            },
        })?;
        let _depth_guard = depth_guard;
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let (metadata, cache) = self.erased_entry(identity, ServiceLifetime::Singleton)?;
        let name = identity.name();
        resolve_singleton_cached(&self.coordinator, name, cache, || {
            invoke_erased_value(metadata, self, name)
        })
    }

    fn erased_entry<T: 'static>(
        &self,
        identity: ServiceIdentity<T>,
        lifetime: ServiceLifetime,
    ) -> Result<
        (&dyn ServiceDescriptorMetadata, &ErasedInstance),
        ResolveError<ErasedConstructorError>,
    > {
        let name = identity.name();
        let (metadata, cache) = match self.lookup(name)? {
            EntryPayload::Service {
                metadata,
                singleton,
            } => (metadata.as_ref(), singleton),
            EntryPayload::Binding { .. } => {
                return Err(ResolveError::TypeMismatch { name });
            }
        };
        if metadata.type_id() != TypeId::of::<T>() {
            return Err(ResolveError::TypeMismatch { name });
        }
        if metadata.lifetime() != lifetime {
            return Err(ResolveError::LifetimeMismatch {
                name,
                found: metadata.lifetime(),
            });
        }
        if metadata.constructor_mode() != ConstructorMode::Sync {
            return Err(ResolveError::ModeMismatch {
                name,
                found: metadata.constructor_mode(),
            });
        }
        if !metadata.supports_erased_invoker() {
            return Err(ResolveError::TypeMismatch { name });
        }
        Ok((metadata, cache))
    }

    pub(crate) fn names(&self) -> Vec<&'static str> {
        self.entries.iter().map(|entry| entry.name).collect()
    }
}

fn invoke_erased_value<T: 'static>(
    metadata: &dyn ServiceDescriptorMetadata,
    services: &FrozenServices,
    name: &'static str,
) -> Result<T, ResolveError<ErasedConstructorError>> {
    match metadata.invoke_erased(services) {
        Ok(boxed) => boxed
            .downcast::<T>()
            .map(|value| *value)
            .map_err(|_| ResolveError::TypeMismatch { name }),
        Err(ErasedInvokeError::Unsupported) => Err(ResolveError::TypeMismatch { name }),
        Err(ErasedInvokeError::Dependency(payload)) => Err(ResolveError::Dependency(
            ErasedConstructorError::new(payload),
        )),
        Err(ErasedInvokeError::Constructor(payload)) => Err(ResolveError::Constructor(
            ErasedConstructorError::new(payload),
        )),
    }
}

#[cfg(test)]
mod tests;
