use std::any::TypeId;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};

use crate::binding;
use crate::graph;
use crate::singleton_slot::{SingletonSlot, resolve_singleton_cached};
use crate::wait_edges::{Coordinator, ResolutionDepthGuard};
use crate::{
    ConstructorMode, DependencyRequest, ErasedInvokeError, ServiceDescriptor, ServiceIdentity,
    ServiceLifetime, erased_error::ErasedConstructorError,
};

pub(crate) type ErasedInstance = SingletonSlot;
pub(crate) type CheckedService<'a, T, I> = (&'a ServiceDescriptor<T, I>, &'a ErasedInstance);

/// Canonical metadata shared by every frozen descriptor.
pub trait ServiceDescriptorMetadata: 'static + Send + Sync {
    /// Erases the descriptor to `Any` for typed resolution.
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

    /// Invokes the synchronous constructor erased. Descriptors without one
    /// report [`ErasedInvokeError::Unsupported`].
    fn invoke_erased(
        &self,
        _services: &FrozenServices,
    ) -> Result<Box<dyn core::any::Any>, ErasedInvokeError> {
        Err(ErasedInvokeError::Unsupported)
    }

    /// Whether this descriptor carries an erased invoker (checked before
    /// the shared cache slot, so support is path-independent).
    fn supports_erased_invoker(&self) -> bool {
        false
    }

    /// Invokes the async constructor erased. Without an async invoker it
    /// reports Unsupported; async resolution falls back to sync when present.
    fn invoke_erased_async<'a>(
        &'a self,
        _services: &'a FrozenServices,
    ) -> crate::ErasedAsyncFuture<'a> {
        Box::pin(async move { Err(ErasedInvokeError::Unsupported) })
    }

    /// Whether this descriptor carries an erased asynchronous invoker.
    fn supports_erased_async_invoker(&self) -> bool {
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
        singleton: Box<ErasedInstance>,
    },
    Binding(Box<BindingEntry>),
}

/// Boxed binding payload so the entry enum stays small.
pub(crate) struct BindingEntry {
    pub(crate) binding: &'static binding::GeneratedBinding,
    pub(crate) resolve: Box<dyn core::any::Any + Send + Sync>,
    pub(crate) resolve_async: Box<dyn core::any::Any + Send + Sync>,
}

impl EntryPayload {
    pub(crate) fn metadata(&self) -> &dyn ServiceDescriptorMetadata {
        match self {
            Self::Service { metadata, .. } => metadata.as_ref(),
            Self::Binding(entry) => entry.binding,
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
    #[doc(hidden)]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Runs an explicit registration function and
    /// freezes only a valid registry, mirroring `Commands::compose` and
    /// `Hooks::compose`. Registration errors propagate instead of
    /// forcing consumers into per-service `.expect()` calls.
    pub fn compose(
        register: impl FnOnce(&mut Self) -> Result<(), ServiceRegistrationError>,
    ) -> Result<FrozenServices, ServiceRegistrationError> {
        let mut services = Self::new();
        register(&mut services)?;
        Ok(services.freeze())
    }

    /// Appends one concrete declaration and its generated binding entries.
    fn push_registered<T: ?Sized + 'static, I: 'static + Send + Sync>(
        &mut self,
        name: &'static str,
        service: ServiceDescriptor<T, I>,
    ) {
        let bindings = service.bindings();
        self.entries.push(Entry {
            name,
            payload: EntryPayload::Service {
                metadata: Box::new(service),
                singleton: Box::new(SingletonSlot::new()),
            },
        });
        self.entries
            .extend(bindings.iter().map(binding::GeneratedBinding::entry));
    }

    /// Registers one declaration without constructing its service.
    #[doc(hidden)]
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
        self.push_registered(name, service);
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
        let old_names: Vec<&'static str> = core::iter::once(name)
            .chain(metadata.bindings().iter().map(|binding| binding.name))
            .collect();

        // Validate the candidate's keys against the entries that remain:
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

        self.push_registered(name, service);
        Ok(())
    }

    /// Consumes this composition and seals it as an immutable registry.
    #[must_use]
    #[doc(hidden)]
    pub fn freeze(self) -> FrozenServices {
        let coordinator = Coordinator::new();
        for entry in &self.entries {
            if let EntryPayload::Service { singleton, .. } = &entry.payload {
                singleton.set_coordinator(&coordinator);
            }
        }
        FrozenServices {
            entries: self.entries,
            graph_validation: OnceLock::new(),
            coordinator,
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
    /// The service constructor mode does not match the requested invocation.
    ModeMismatch {
        name: &'static str,
        found: ConstructorMode,
    },
    /// The declared dependency graph is invalid.
    Graph { error: graph::DependencyGraphError },
    /// A dependency of the requested service failed to resolve.
    Dependency(E),
    /// The constructor ran and returned an error; no fallback instance exists.
    Constructor(E),
    /// A caller waiting on an in-progress singleton attempt was cancelled
    Cancelled { name: &'static str },
}

impl<E> ResolveError<E> {
    /// Maps only the constructor/dependency payload, leaving the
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
                "service '{name}' has constructor mode {found:?}, which does not match the requested invocation"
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
pub trait SyncTransientConstructor<T> {
    /// The constructor failure type.
    type Error;

    /// Invokes the constructor, resolving declared dependencies through `services`.
    fn call(&self, services: &FrozenServices) -> Result<T, Self::Error>;

    /// Maps a failure to its resolution error (default: `Constructor`).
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

/// Calls an asynchronous constructor and returns its owned output when polled.
pub trait AsyncTransientConstructor<T> {
    /// The constructor failure type.
    type Error;

    /// Invokes the constructor, resolving declared dependencies through `services`.
    fn call<'a>(
        &'a self,
        services: &'a FrozenServices,
    ) -> Pin<Box<dyn Future<Output = Result<T, Self::Error>> + Send + 'a>>;

    /// Maps a failure to its resolution error (default: `Constructor`).
    fn into_resolve_error(error: Self::Error) -> ResolveError<Self::Error> {
        ResolveError::Constructor(error)
    }
}

impl<T> AsyncTransientConstructor<T> for fn() -> T
where
    T: Send + 'static,
{
    type Error = core::convert::Infallible;
    fn call<'a>(
        &'a self,
        _s: &'a FrozenServices,
    ) -> Pin<Box<dyn Future<Output = Result<T, Self::Error>> + Send + 'a>> {
        let v = self();
        Box::pin(async move { Ok(v) })
    }
}

impl<T, E> AsyncTransientConstructor<T> for fn() -> Result<T, E>
where
    T: Send + 'static,
{
    type Error = E;
    fn call<'a>(
        &'a self,
        _s: &'a FrozenServices,
    ) -> Pin<Box<dyn Future<Output = Result<T, Self::Error>> + Send + 'a>> {
        // Invoke inside the async block: the future captures only the
        // function pointer, so a non-`Send` error type stays usable.
        Box::pin(async move { self() })
    }
}

impl<T> AsyncTransientConstructor<T> for fn(&FrozenServices) -> T
where
    T: Send + 'static,
{
    type Error = core::convert::Infallible;
    fn call<'a>(
        &'a self,
        s: &'a FrozenServices,
    ) -> Pin<Box<dyn Future<Output = Result<T, Self::Error>> + Send + 'a>> {
        let v = self(s);
        Box::pin(async move { Ok(v) })
    }
}

impl<T, E> AsyncTransientConstructor<T> for fn(&FrozenServices) -> Result<T, E>
where
    T: Send + 'static,
{
    type Error = E;
    fn call<'a>(
        &'a self,
        s: &'a FrozenServices,
    ) -> Pin<Box<dyn Future<Output = Result<T, Self::Error>> + Send + 'a>> {
        Box::pin(async move { self(s) })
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

    /// Checked lookup for both modes; `require_sync` rejects non-sync modes.
    pub(crate) fn checked<T: 'static, I: 'static, E>(
        &self,
        identity: ServiceIdentity<T>,
        lifetime: ServiceLifetime,
        require_sync: bool,
    ) -> Result<CheckedService<'_, T, I>, ResolveError<E>> {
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
        if require_sync && descriptor.constructor_mode() != ConstructorMode::Sync {
            return Err(ResolveError::ModeMismatch {
                name,
                found: descriptor.constructor_mode(),
            });
        }
        Ok((descriptor, cache))
    }

    /// Resolves a synchronous transient service, constructing a new owned `T`.
    pub fn resolve_transient<T: 'static, I: SyncTransientConstructor<T> + 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<T, ResolveError<I::Error>> {
        let _depth_guard = depth_guard_or_cycle(identity.name())?;
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let (descriptor, _) =
            self.checked::<T, I, I::Error>(identity, ServiceLifetime::Transient, true)?;
        descriptor
            .invocation()
            .as_inner()
            .call(self)
            .map_err(I::into_resolve_error)
    }

    /// Resolves a sync singleton as shared `Arc<T>`; failures never cached.
    pub fn resolve_singleton<T: 'static + Send + Sync, I: SyncTransientConstructor<T> + 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Arc<T>, ResolveError<I::Error>> {
        // Depth guard precedes the cache path (issue #233): a cached
        let _depth_guard = depth_guard_or_cycle(identity.name())?;
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let (descriptor, cache) =
            self.checked::<T, I, I::Error>(identity, ServiceLifetime::Singleton, true)?;
        resolve_singleton_cached(&self.coordinator, identity.name(), cache, || {
            let _construction_guard = depth_guard_or_cycle(identity.name())?;
            descriptor
                .invocation()
                .as_inner()
                .call(self)
                .map_err(I::into_resolve_error)
        })
    }

    /// Resolves a synchronous erased transient service, constructing a new
    /// owned `T`. See [`resolve_transient`](Self::resolve_transient).
    pub fn resolve_transient_erased<T: 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<T, ResolveError<ErasedConstructorError>> {
        let _depth_guard = depth_guard_or_cycle(identity.name())?;
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let (metadata, _) = self.erased_entry(identity, ServiceLifetime::Transient, false)?;
        invoke_erased_value(metadata, self, identity.name())
    }

    /// Resolves a synchronous erased singleton service as shared `Arc<T>`.
    /// See [`resolve_singleton`](Self::resolve_singleton).
    pub fn resolve_singleton_erased<T: 'static + Send + Sync>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Arc<T>, ResolveError<ErasedConstructorError>> {
        let _depth_guard = depth_guard_or_cycle(identity.name())?;
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let (metadata, cache) = self.erased_entry(identity, ServiceLifetime::Singleton, false)?;
        let name = identity.name();
        resolve_singleton_cached(&self.coordinator, name, cache, || {
            invoke_erased_value(metadata, self, name)
        })
    }

    /// Shared erased-entry checks: sync requires sync mode + sync invoker;
    /// async accepts either invoker mode.
    fn erased_entry<T: 'static>(
        &self,
        identity: ServiceIdentity<T>,
        lifetime: ServiceLifetime,
        asynchronous: bool,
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
            EntryPayload::Binding(_) => {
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
        if !asynchronous && metadata.constructor_mode() != ConstructorMode::Sync {
            return Err(ResolveError::ModeMismatch {
                name,
                found: metadata.constructor_mode(),
            });
        }
        // Async declarations without an async invoker are still resolvable
        let supported = if asynchronous {
            metadata.supports_erased_invoker() || metadata.supports_erased_async_invoker()
        } else {
            metadata.supports_erased_invoker()
        };
        if !supported {
            return Err(ResolveError::TypeMismatch { name });
        }
        Ok((metadata, cache))
    }

    pub(crate) fn names(&self) -> Vec<&'static str> {
        self.entries.iter().map(|entry| entry.name).collect()
    }
}

/// Maps one erased invocation outcome to the typed resolution result.
fn erased_outcome<T: 'static>(
    result: Result<Box<dyn core::any::Any>, ErasedInvokeError>,
    name: &'static str,
) -> Result<T, ResolveError<ErasedConstructorError>> {
    match result {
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

/// Enters one resolution step or reports the reentrancy cycle.
fn depth_guard_or_cycle<E>(name: &'static str) -> Result<ResolutionDepthGuard, ResolveError<E>> {
    // Issue #233.
    ResolutionDepthGuard::enter().ok_or_else(|| ResolveError::Graph {
        error: graph::DependencyGraphError::Cycle { path: vec![name] },
    })
}

fn invoke_erased_value<T: 'static>(
    metadata: &dyn ServiceDescriptorMetadata,
    services: &FrozenServices,
    name: &'static str,
) -> Result<T, ResolveError<ErasedConstructorError>> {
    erased_outcome(metadata.invoke_erased(services), name)
}

mod async_resolution;

#[cfg(test)]
mod tests;

/// Error returned when a service descriptor cannot be registered.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceRegistrationError {
    /// The descriptor was created manually instead of by a service attribute.
    NotGenerated { name: &'static str },
    /// A declaration with the same key is already registered.
    Duplicate { name: &'static str },
    /// An explicit replacement targeted a key that is not registered.
    Missing { name: &'static str },
    /// An explicit replacement targeted a generated trait binding rather
    /// than the concrete service that owns it.
    Binding { name: &'static str },
}

impl ServiceRegistrationError {
    /// Name of the rejected service declaration.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::NotGenerated { name }
            | Self::Duplicate { name }
            | Self::Missing { name }
            | Self::Binding { name } => name,
        }
    }
}

impl core::fmt::Display for ServiceRegistrationError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotGenerated { name } => write!(formatter, "service '{name}' is not generated"),
            Self::Duplicate { name } => write!(formatter, "service '{name}' is already registered"),
            Self::Missing { name } => write!(formatter, "service '{name}' is not registered"),
            Self::Binding { name } => write!(
                formatter,
                "service '{name}' is a generated trait binding, not a concrete service"
            ),
        }
    }
}

impl std::error::Error for ServiceRegistrationError {}

/// Alias for the registration/replacement error type.
pub type ServiceReplacementError = ServiceRegistrationError;
