use std::any::TypeId;
use std::sync::{Arc, Mutex};

use crate::binding;
use crate::graph;
use crate::{
    ConstructorMode, DependencyRequest, ServiceDescriptor, ServiceIdentity, ServiceLifetime,
    ServiceRegistrationError,
};

pub(crate) struct SingletonState {
    pub(crate) value: Option<Box<dyn core::any::Any + Send + Sync>>,
    pub(crate) building: bool,
    pub(crate) owner: Option<std::thread::ThreadId>,
}

pub(crate) struct SingletonSlot {
    pub(crate) state: Mutex<SingletonState>,
    pub(crate) condvar: std::sync::Condvar,
}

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
                singleton: SingletonSlot {
                    state: Mutex::new(SingletonState {
                        value: None,
                        building: false,
                        owner: None,
                    }),
                    condvar: std::sync::Condvar::new(),
                },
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
    /// The replacement key (and its generated trait bindings) must already be
    /// registered; replacing a missing key is an error. Ordinary duplicate
    /// registration remains rejected by [`Self::register`].
    pub fn replace<T: ?Sized + 'static, I: 'static + Send + Sync>(
        &mut self,
        service: ServiceDescriptor<T, I>,
    ) -> Result<(), ServiceRegistrationError> {
        self.replace_entry(service)
    }

    /// Alias for [`Self::replace`].
    pub fn replace_service<T: ?Sized + 'static, I: 'static + Send + Sync>(
        &mut self,
        service: ServiceDescriptor<T, I>,
    ) -> Result<(), ServiceRegistrationError> {
        self.replace(service)
    }

    /// Alias for [`Self::replace`].
    pub fn replace_registration<T: ?Sized + 'static, I: 'static + Send + Sync>(
        &mut self,
        service: ServiceDescriptor<T, I>,
    ) -> Result<(), ServiceRegistrationError> {
        self.replace(service)
    }

    fn replace_entry<T: ?Sized + 'static, I: 'static + Send + Sync>(
        &mut self,
        service: ServiceDescriptor<T, I>,
    ) -> Result<(), ServiceRegistrationError> {
        let name = service.identity().name();
        if !service.generated {
            return Err(ServiceRegistrationError::NotGenerated { name });
        }
        if !self.contains(name) {
            return Err(ServiceRegistrationError::Missing { name });
        }

        // Collect the names owned by the currently registered entry, including
        // its generated trait bindings, so replacement removes the whole old
        // declaration rather than leaving stale views behind.
        let old_names: Vec<&'static str> = {
            let mut names = Vec::new();
            if let Some(entry) = self.entries.iter().find(|entry| entry.name == name) {
                names.push(entry.name);
                if let EntryPayload::Service { metadata, .. } = &entry.payload {
                    for binding in metadata.bindings() {
                        names.push(binding.name);
                    }
                }
            }
            names
        };

        // Validate the new descriptor's keys against the remaining entries.
        let new_names = core::iter::once(name).chain(service.bindings().iter().map(|b| b.name));
        let mut seen: Vec<&'static str> = Vec::new();
        for new_name in new_names.clone() {
            if old_names.contains(&new_name) {
                continue;
            }
            if self
                .entries
                .iter()
                .any(|entry| entry.name == new_name && !old_names.contains(&entry.name))
            {
                return Err(ServiceRegistrationError::Duplicate { name: new_name });
            }
            if seen.contains(&new_name) {
                return Err(ServiceRegistrationError::Duplicate { name: new_name });
            }
            seen.push(new_name);
        }

        // Remove the old declaration (main entry and its trait bindings).
        self.entries
            .retain(|entry| !old_names.contains(&entry.name));

        let bindings = service.bindings();
        // Push the replacement.
        self.entries.push(Entry {
            name,
            payload: EntryPayload::Service {
                metadata: Box::new(service),
                singleton: SingletonSlot {
                    state: Mutex::new(SingletonState {
                        value: None,
                        building: false,
                        owner: None,
                    }),
                    condvar: std::sync::Condvar::new(),
                },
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
    /// The constructor ran and returned an error; no fallback instance exists.
    Constructor(E),
}

impl<E> ResolveError<E> {
    pub(crate) fn map_constructor<F>(self, map: impl FnOnce(E) -> F) -> ResolveError<F> {
        match self {
            Self::Missing { name } => ResolveError::Missing { name },
            Self::TypeMismatch { name } => ResolveError::TypeMismatch { name },
            Self::LifetimeMismatch { name, found } => {
                ResolveError::LifetimeMismatch { name, found }
            }
            Self::ModeMismatch { name, found } => ResolveError::ModeMismatch { name, found },
            Self::Graph { error } => ResolveError::Graph { error },
            Self::Constructor(error) => ResolveError::Constructor(map(error)),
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
            Self::Constructor(error) => write!(formatter, "service constructor failed: {error}"),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for ResolveError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Constructor(error) => Some(error),
            _ => None,
        }
    }
}

/// Calls a synchronous no-dependency constructor and returns its owned output.
///
/// The trait is implemented for infallible (`fn() -> T`) and fallible
/// (`fn() -> Result<T, E>`) function pointers. It is a resolution mechanism,
/// not a registration or manual-factory API.
pub trait SyncTransientConstructor<T> {
    /// The constructor failure type.
    type Error;

    /// Invokes the constructor, resolving declared dependencies through `services`.
    fn call(&self, services: &FrozenServices) -> Result<T, Self::Error>;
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
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let (descriptor, _) = self.checked_sync::<T, I>(identity, ServiceLifetime::Transient)?;
        descriptor
            .invocation()
            .as_inner()
            .call(self)
            .map_err(ResolveError::Constructor)
    }

    /// Resolves a synchronous singleton service, returning a shared `Arc<T>`.
    ///
    /// The constructor runs lazily on the first successful resolution. Later
    /// calls return cloned handles to the same instance; no value is cloned and
    /// ownership of the singleton is not transferred. Separate frozen registries
    /// keep separate instances. A constructor failure is returned to the caller
    /// and does not cache a fallback instance.
    ///
    /// # Errors
    ///
    /// Returns [`ResolveError`] when the service is missing, the stored
    /// descriptor does not match the requested service/invocation, the
    /// descriptor is not a synchronous singleton, or the constructor returns
    /// an error.
    pub fn resolve_singleton<T: 'static + Send + Sync, I: SyncTransientConstructor<T> + 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Arc<T>, ResolveError<I::Error>> {
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let (descriptor, cache) =
            self.checked_sync::<T, I>(identity, ServiceLifetime::Singleton)?;
        loop {
            let mut guard = cache
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if let Some(existing) = guard.value.as_ref() {
                let arc = existing
                    .downcast_ref::<Arc<T>>()
                    .expect("singleton cache type matches descriptor");
                return Ok(Arc::clone(arc));
            }
            if guard.building {
                // Avoid self-deadlock on a reentrant same-thread cycle.
                if guard.owner == Some(std::thread::current().id()) {
                    return Err(ResolveError::Graph {
                        error: graph::DependencyGraphError::Cycle {
                            path: vec![identity.name()],
                        },
                    });
                }
                guard = cache
                    .condvar
                    .wait(guard)
                    .unwrap_or_else(|poison| poison.into_inner());
                continue;
            }

            // Become the constructing owner without holding the state lock during
            // the user constructor.
            guard.building = true;
            guard.owner = Some(std::thread::current().id());
            drop(guard);

            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                descriptor.invocation().as_inner().call(self)
            }));

            let mut guard = cache
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.building = false;
            guard.owner = None;

            match result {
                Ok(Ok(value)) => {
                    let arc = Arc::new(value);
                    guard.value =
                        Some(Box::new(Arc::clone(&arc)) as Box<dyn core::any::Any + Send + Sync>);
                    cache.condvar.notify_all();
                    return Ok(arc);
                }
                Ok(Err(error)) => {
                    // Failure is not cached.
                    guard.value = None;
                    cache.condvar.notify_all();
                    return Err(ResolveError::Constructor(error));
                }
                Err(panic) => {
                    guard.value = None;
                    cache.condvar.notify_all();
                    std::panic::resume_unwind(panic);
                }
            }
        }
    }

    pub(crate) fn names(&self) -> Vec<&'static str> {
        self.entries.iter().map(|entry| entry.name).collect()
    }
}
