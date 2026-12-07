//! Parser-neutral service descriptor contracts and declarative composition.
//!
//! [`Services`] records generated declarations only. [`Services::freeze`]
//! consumes the composition into a [`FrozenServices`] registry whose sealed
//! lookups expose the same descriptors. No constructor runs during registration
//! or freeze, and the mutable composition has no resolution path.
mod binding;
mod graph;
mod optional;
mod wait_edges;

use std::any::TypeId;

pub use binding::{ConstructorFailure, TraitResolveError};
#[doc(hidden)]
pub use binding::{GeneratedBinding, erase_binding, generated_binding, resolve_binding_target};
pub use graph::{DependencyGraph, DependencyGraphError, DependencyNode};

/// Lifetime of a declared service.
///
/// Transient services are consumed as owned `T`. Singleton services are shared
/// as `Arc<T>`. No other lifetimes are part of the initial contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ServiceLifetime {
    /// A new owned instance is constructed for each resolution.
    Transient,
    /// One shared instance is constructed lazily and reused after success.
    Singleton,
}

/// Construction mode declared by a service constructor.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ConstructorMode {
    /// The constructor runs synchronously.
    Sync,
    /// The constructor is asynchronous. Polling/execution is external.
    Async,
}

/// Whether a dependency must be present for resolution to succeed.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum DependencyKind {
    /// Resolution fails when the dependency is absent.
    Required,
    /// Resolution returns `None` only when the dependency is absent.
    Optional,
}

/// Typed identity of a declared service.
///
/// The type parameter carries the service type at the declaration site. The
/// name is a stable, parser-neutral identifier for inspection and diagnostics.
pub struct ServiceIdentity<T: ?Sized> {
    name: &'static str,
    _service: core::marker::PhantomData<fn() -> T>,
}

impl<T: ?Sized> Copy for ServiceIdentity<T> {}

impl<T: ?Sized> Clone for ServiceIdentity<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> PartialEq for ServiceIdentity<T> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl<T: ?Sized> Eq for ServiceIdentity<T> {}

impl<T: ?Sized> core::hash::Hash for ServiceIdentity<T> {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

impl<T: ?Sized> core::fmt::Debug for ServiceIdentity<T> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("ServiceIdentity")
            .field("name", &self.name)
            .finish()
    }
}

impl<T: ?Sized> ServiceIdentity<T> {
    /// Creates a typed service identity.
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            _service: core::marker::PhantomData,
        }
    }

    /// The stable service name.
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Erases the service type for heterogeneous dependency lists.
    pub const fn as_ref(&self) -> ServiceIdentityRef {
        ServiceIdentityRef { name: self.name }
    }
}

/// Type-erased service identity used by ordered dependency requests.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ServiceIdentityRef {
    name: &'static str,
}

impl ServiceIdentityRef {
    /// Creates a type-erased service identity.
    pub const fn new(name: &'static str) -> Self {
        Self { name }
    }

    /// The stable service name.
    pub const fn name(&self) -> &'static str {
        self.name
    }
}

/// Ownership mode requested for a declared dependency.
///
/// `Owned` consumes the dependency as `T`; `Shared` consumes it as `Arc<T>`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum DependencyOwnership {
    /// The dependency is consumed as an owned value.
    Owned,
    /// The dependency is consumed as a shared `Arc<T>`.
    Shared,
    /// Ownership is not recorded by the legacy request.
    Unknown,
}
/// Type identity used when a legacy dependency request does not record one.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct UnknownDependency;

/// One ordered dependency request declared by a service constructor.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct DependencyRequest {
    identity: ServiceIdentityRef,
    kind: DependencyKind,
    type_id: TypeId,
    ownership: DependencyOwnership,
}

impl DependencyRequest {
    /// Declares a required dependency.
    ///
    /// This compatibility constructor records only the service identity. Generated
    /// metadata should use [`Self::required_typed`] so type identity and
    /// ownership remain explicit.
    pub const fn required(identity: ServiceIdentityRef) -> Self {
        Self {
            identity,
            kind: DependencyKind::Required,
            type_id: TypeId::of::<UnknownDependency>(),
            ownership: DependencyOwnership::Unknown,
        }
    }

    /// Declares an optional dependency.
    ///
    /// This compatibility constructor records only the service identity. Generated
    /// metadata should use [`Self::optional_typed`] so type identity and
    /// ownership remain explicit.
    pub const fn optional(identity: ServiceIdentityRef) -> Self {
        Self {
            identity,
            kind: DependencyKind::Optional,
            type_id: TypeId::of::<UnknownDependency>(),
            ownership: DependencyOwnership::Unknown,
        }
    }

    /// Narrow typed construction path for generated dependency metadata.
    pub const fn required_typed(
        identity: ServiceIdentityRef,
        type_id: TypeId,
        ownership: DependencyOwnership,
    ) -> Self {
        Self {
            identity,
            kind: DependencyKind::Required,
            type_id,
            ownership,
        }
    }

    /// Narrow typed construction path for generated dependency metadata.
    pub const fn optional_typed(
        identity: ServiceIdentityRef,
        type_id: TypeId,
        ownership: DependencyOwnership,
    ) -> Self {
        Self {
            identity,
            kind: DependencyKind::Optional,
            type_id,
            ownership,
        }
    }

    /// The requested service identity.
    pub const fn identity(&self) -> ServiceIdentityRef {
        self.identity
    }

    /// Whether the dependency is required or optional.
    pub const fn kind(&self) -> DependencyKind {
        self.kind
    }

    /// Expected type identity of the requested dependency.
    pub const fn type_id(&self) -> TypeId {
        self.type_id
    }

    /// Requested ownership mode of the dependency.
    pub const fn ownership(&self) -> DependencyOwnership {
        self.ownership
    }
}

/// Opaque invocation contract carried by a service descriptor.
///
/// Generated code constructs this value; consumers inspect the descriptor
/// without calling it. The wrapped value is intentionally not executable
/// through this contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Invocation<I> {
    inner: I,
}

impl<I> Invocation<I> {
    /// Wraps a generated invocation contract.
    pub const fn new(inner: I) -> Self {
        Self { inner }
    }

    /// Borrows the opaque invocation contract.
    pub const fn as_inner(&self) -> &I {
        &self.inner
    }
}

/// Parser-neutral metadata for one declared service.
///
/// The descriptor is inspectable without executing constructor code. The
/// invocation contract is opaque and type-checked at the declaration site.
pub struct ServiceDescriptor<T: ?Sized, I> {
    identity: ServiceIdentity<T>,
    lifetime: ServiceLifetime,
    constructor_mode: ConstructorMode,
    dependencies: &'static [DependencyRequest],
    invocation: Invocation<I>,
    generated: bool,
    bindings: &'static [GeneratedBinding],
}

impl<T: ?Sized, I: core::fmt::Debug> core::fmt::Debug for ServiceDescriptor<T, I> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("ServiceDescriptor")
            .field("identity", &self.identity)
            .field("lifetime", &self.lifetime)
            .field("constructor_mode", &self.constructor_mode)
            .field("dependencies", &self.dependencies)
            .field("invocation", &self.invocation)
            .field("generated", &self.generated)
            .field("bindings", &self.bindings)
            .finish()
    }
}

impl<T: ?Sized, I: Copy> Copy for ServiceDescriptor<T, I> {}

impl<T: ?Sized, I: Clone> Clone for ServiceDescriptor<T, I> {
    fn clone(&self) -> Self {
        Self {
            identity: self.identity,
            lifetime: self.lifetime,
            constructor_mode: self.constructor_mode,
            dependencies: self.dependencies,
            invocation: self.invocation.clone(),
            generated: self.generated,
            bindings: self.bindings,
        }
    }
}

impl<T: ?Sized, I: PartialEq> PartialEq for ServiceDescriptor<T, I> {
    fn eq(&self, other: &Self) -> bool {
        self.identity == other.identity
            && self.lifetime == other.lifetime
            && self.constructor_mode == other.constructor_mode
            && self.dependencies == other.dependencies
            && self.invocation == other.invocation
            && self.generated == other.generated
            && self
                .bindings
                .iter()
                .map(|binding| binding.name)
                .eq(other.bindings.iter().map(|binding| binding.name))
    }
}

impl<T: ?Sized, I: Eq> Eq for ServiceDescriptor<T, I> {}

impl<T: ?Sized, I> ServiceDescriptor<T, I> {
    /// Creates a service descriptor with its opaque invocation contract.
    pub const fn new(
        identity: ServiceIdentity<T>,
        lifetime: ServiceLifetime,
        constructor_mode: ConstructorMode,
        dependencies: &'static [DependencyRequest],
        invocation: I,
    ) -> Self {
        Self {
            identity,
            lifetime,
            constructor_mode,
            dependencies,
            invocation: Invocation::new(invocation),
            generated: false,
            bindings: &[],
        }
    }

    /// Creates a descriptor marked as emitted by a service declaration macro.
    #[doc(hidden)]
    pub const fn generated(
        identity: ServiceIdentity<T>,
        lifetime: ServiceLifetime,
        constructor_mode: ConstructorMode,
        dependencies: &'static [DependencyRequest],
        invocation: I,
    ) -> Self {
        Self {
            identity,
            lifetime,
            constructor_mode,
            dependencies,
            invocation: Invocation::new(invocation),
            generated: true,
            bindings: &[],
        }
    }

    /// The typed service identity.
    pub const fn identity(&self) -> ServiceIdentity<T> {
        self.identity
    }

    /// The declared lifetime.
    pub const fn lifetime(&self) -> ServiceLifetime {
        self.lifetime
    }

    /// The declared constructor mode.
    pub const fn constructor_mode(&self) -> ConstructorMode {
        self.constructor_mode
    }

    /// Ordered dependency requests as declared by the constructor.
    pub const fn dependencies(&self) -> &'static [DependencyRequest] {
        self.dependencies
    }

    /// The opaque invocation contract.
    pub const fn invocation(&self) -> &Invocation<I> {
        &self.invocation
    }
}

impl<T: ?Sized + 'static, I: 'static> ServiceDescriptorMetadata for ServiceDescriptor<T, I> {
    fn as_any(&self) -> &dyn core::any::Any {
        self
    }

    fn type_id(&self) -> TypeId {
        TypeId::of::<T>()
    }

    fn lifetime(&self) -> ServiceLifetime {
        self.lifetime
    }

    fn constructor_mode(&self) -> ConstructorMode {
        self.constructor_mode
    }

    fn dependencies(&self) -> &'static [DependencyRequest] {
        self.dependencies
    }

    fn generated(&self) -> bool {
        self.generated
    }

    fn bindings(&self) -> &'static [binding::GeneratedBinding] {
        self.bindings
    }
}

/// Error returned when a service descriptor cannot be registered.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceRegistrationError {
    /// The descriptor was created manually instead of by a service attribute.
    NotGenerated { name: &'static str },
    /// A declaration with the same key is already registered.
    Duplicate { name: &'static str },
}

impl ServiceRegistrationError {
    /// Name of the rejected service declaration.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::NotGenerated { name } | Self::Duplicate { name } => name,
        }
    }
}

impl core::fmt::Display for ServiceRegistrationError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotGenerated { name } => write!(formatter, "service '{name}' is not generated"),
            Self::Duplicate { name } => write!(formatter, "service '{name}' is already registered"),
        }
    }
}

impl std::error::Error for ServiceRegistrationError {}

use std::sync::{Arc, Mutex};

type ErasedInstance = Mutex<Option<Box<dyn core::any::Any>>>;
type CheckedService<'a, T, I> = (&'a ServiceDescriptor<T, I>, &'a ErasedInstance);

/// Canonical metadata shared by every frozen descriptor.
pub trait ServiceDescriptorMetadata: 'static {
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

struct Entry {
    name: &'static str,
    payload: EntryPayload,
}

enum EntryPayload {
    Service {
        metadata: Box<dyn ServiceDescriptorMetadata>,
        singleton: ErasedInstance,
    },
    Binding {
        binding: &'static binding::GeneratedBinding,
        resolve: Box<dyn core::any::Any>,
    },
}

impl EntryPayload {
    fn metadata(&self) -> &dyn ServiceDescriptorMetadata {
        match self {
            Self::Service { metadata, .. } => metadata.as_ref(),
            Self::Binding { binding, .. } => *binding,
        }
    }

    fn service(&self) -> Option<&ErasedInstance> {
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
    entries: Vec<Entry>,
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
    pub fn register<T: ?Sized + 'static, I: 'static>(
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
                singleton: Mutex::new(None),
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

    fn names(&self) -> Vec<&'static str> {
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
    fn map_constructor<F>(self, map: impl FnOnce(E) -> F) -> ResolveError<F> {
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

    /// Invokes the constructor.
    fn call(&self) -> Result<T, Self::Error>;
}

impl<T> SyncTransientConstructor<T> for fn() -> T {
    type Error = core::convert::Infallible;

    fn call(&self) -> Result<T, Self::Error> {
        Ok((*self)())
    }
}

impl<T, E> SyncTransientConstructor<T> for fn() -> Result<T, E> {
    type Error = E;

    fn call(&self) -> Result<T, Self::Error> {
        (*self)()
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
    entries: Vec<Entry>,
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

    fn lookup<E>(&self, name: &'static str) -> Result<&EntryPayload, ResolveError<E>> {
        self.entries
            .iter()
            .find(|entry| entry.name == name)
            .map(|entry| &entry.payload)
            .ok_or(ResolveError::Missing { name })
    }

    fn checked_sync<T: 'static, I: SyncTransientConstructor<T> + 'static>(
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
            .call()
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
    pub fn resolve_singleton<T: 'static, I: SyncTransientConstructor<T> + 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Arc<T>, ResolveError<I::Error>> {
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let (descriptor, cache) =
            self.checked_sync::<T, I>(identity, ServiceLifetime::Singleton)?;
        let mut guard = cache.lock().unwrap_or_else(|poison| poison.into_inner());
        if let Some(existing) = guard.as_ref() {
            let arc = existing
                .downcast_ref::<Arc<T>>()
                .expect("singleton cache type matches descriptor");
            return Ok(Arc::clone(arc));
        }
        let value = descriptor
            .invocation()
            .as_inner()
            .call()
            .map_err(ResolveError::Constructor)?;
        let arc = Arc::new(value);
        *guard = Some(Box::new(Arc::clone(&arc)));
        Ok(arc)
    }

    fn names(&self) -> Vec<&'static str> {
        self.entries.iter().map(|entry| entry.name).collect()
    }
}
