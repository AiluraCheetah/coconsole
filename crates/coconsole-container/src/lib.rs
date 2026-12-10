//! Parser-neutral service descriptor contracts and declarative composition.
//!
//! [`Services`] records generated declarations only. [`Services::freeze`]
//! consumes the composition into a [`FrozenServices`] registry whose sealed
//! lookups expose the same descriptors. No constructor runs during registration
//! or freeze, and the mutable composition has no resolution path.
mod binding;
mod erased_error;
mod graph;
mod invocation;
mod optional;
mod singleton_slot;
mod wait_edges;

use std::{
    any::{Any, TypeId},
    future::Future,
    pin::Pin,
};

#[doc(hidden)]
pub use binding::{
    CaptureConstructorFailure, ConstructorFailureValue, GeneratedBinding, erase_binding,
    erase_binding_async, erase_binding_none, generated_binding, generated_binding_with_async,
};
pub use binding::{ConstructorFailure, TraitResolveError};
pub use graph::{DependencyGraph, DependencyGraphError, DependencyNode};
pub use invocation::{
    TypedAsyncServiceInvoker, TypedInvokeError, TypedServiceInvoker, erase_trait_resolution_error,
};

/// Erased synchronous invocation emitted by a service declaration.
///
/// The generated invoker boxes the constructed value on success. On failure
/// it reports [`ErasedInvokeError::Constructor`] for the constructor's own
/// error or [`ErasedInvokeError::Dependency`] for a failed dependency
/// resolution. The payload keeps the failure's source where its type
/// supports it (see [`ErasedConstructorError`]) and its `Display` message
/// otherwise, so erased consumers keep both without naming the concrete
/// error type in the resolution signature. It lets consumers resolve a
/// service without naming the descriptor's invocation shape, which encodes
/// whether the constructor declares dependencies or tolerates fallibility.
#[doc(hidden)]
pub type ErasedServiceInvoker = fn(&FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError>;

/// Erased asynchronous invocation emitted by an async service declaration.
///
/// The generated invoker returns a future that resolves the declared
/// dependencies through the frozen registry and then runs the async
/// constructor, boxing its value. Polling that future is the executor's job;
/// resolution adds no blocking wait for async singleton coordination and
/// drives no hidden runtime; synchronous constructors still run inline on
/// the polling thread and may block it. Failure modes mirror
/// [`ErasedServiceInvoker`].
/// Boxed future returned by an erased asynchronous invoker.
#[doc(hidden)]
pub type ErasedAsyncFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Box<dyn Any>, ErasedInvokeError>> + Send + 'a>>;

#[doc(hidden)]
pub type ErasedAsyncServiceInvoker = for<'a> fn(&'a FrozenServices) -> ErasedAsyncFuture<'a>;

/// Failure mode of an erased invocation.
#[doc(hidden)]
pub enum ErasedInvokeError {
    /// The descriptor carries no erased invoker for the requested mode (for
    /// example a manual descriptor).
    Unsupported,
    /// A dependency of the requested service failed to resolve. The payload
    /// carries that resolution failure (with the failing dependency key),
    /// kept distinct from the requested constructor's own error.
    Dependency(Box<dyn Any>),
    /// The constructor ran and returned its error. The payload preserves
    /// the error as its source where the error type supports it, and its
    /// message otherwise.
    Constructor(Box<dyn Any>),
}

impl core::fmt::Debug for ErasedInvokeError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Unsupported => write!(formatter, "Unsupported"),
            Self::Dependency(_) => write!(formatter, "Dependency(..)"),
            Self::Constructor(_) => write!(formatter, "Constructor(..)"),
        }
    }
}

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
    erased_invoker: Option<ErasedServiceInvoker>,
    erased_async_invoker: Option<ErasedAsyncServiceInvoker>,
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
            .field("erased_invoker", &self.erased_invoker)
            .field("erased_async_invoker", &self.erased_async_invoker)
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
            erased_invoker: self.erased_invoker,
            erased_async_invoker: self.erased_async_invoker,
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
            erased_invoker: None,
            erased_async_invoker: None,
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
            erased_invoker: None,
            erased_async_invoker: None,
        }
    }

    /// Attaches the erased synchronous invoker emitted by a service declaration.
    #[doc(hidden)]
    pub const fn with_erased_invoker(mut self, invoker: ErasedServiceInvoker) -> Self {
        self.erased_invoker = Some(invoker);
        self
    }

    /// Attaches the erased asynchronous invoker emitted by an async service declaration.
    #[doc(hidden)]
    pub const fn with_erased_async_invoker(mut self, invoker: ErasedAsyncServiceInvoker) -> Self {
        self.erased_async_invoker = Some(invoker);
        self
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

impl<T: ?Sized + 'static, I: 'static + Send + Sync> ServiceDescriptorMetadata
    for ServiceDescriptor<T, I>
{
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

    fn invoke_erased(&self, services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
        match self.erased_invoker {
            Some(invoker) => invoker(services),
            None => Err(ErasedInvokeError::Unsupported),
        }
    }

    fn supports_erased_invoker(&self) -> bool {
        self.erased_invoker.is_some()
    }

    fn invoke_erased_async<'a>(
        &'a self,
        services: &'a FrozenServices,
    ) -> Pin<Box<dyn Future<Output = Result<Box<dyn Any>, ErasedInvokeError>> + Send + 'a>> {
        match self.erased_async_invoker {
            Some(invoker) => invoker(services),
            None => Box::pin(async move { Err(ErasedInvokeError::Unsupported) }),
        }
    }

    fn supports_erased_async_invoker(&self) -> bool {
        self.erased_async_invoker.is_some()
    }
}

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

mod registry;
pub use erased_error::*;
pub use registry::*;
