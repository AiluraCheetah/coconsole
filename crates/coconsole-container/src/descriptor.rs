//! Service descriptors: lifetime, constructor mode, and the typed
//! descriptor carrying a service's invocation contract.

use std::any::{Any, TypeId};
use std::future::Future;
use std::pin::Pin;

use crate::{
    DependencyRequest, ErasedAsyncServiceInvoker, ErasedInvokeError, ErasedServiceInvoker,
    FrozenServices, GeneratedBinding, Invocation, ServiceDescriptorMetadata, ServiceIdentity,
};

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

/// Parser-neutral metadata for one declared service.
///
/// The descriptor is inspectable without executing constructor code. The
/// invocation contract is opaque and type-checked at the declaration site.
pub struct ServiceDescriptor<T: ?Sized, I> {
    /// Declared service identity.
    pub(crate) identity: ServiceIdentity<T>,
    /// Declared lifetime (transient or singleton).
    pub(crate) lifetime: ServiceLifetime,
    /// Declared constructor mode (sync or async).
    pub(crate) constructor_mode: ConstructorMode,
    /// Ordered dependency requests as declared.
    pub(crate) dependencies: &'static [DependencyRequest],
    /// Opaque invocation contract (not executable through this type).
    pub(crate) invocation: Invocation<I>,
    /// Whether a service declaration macro produced this descriptor.
    pub(crate) generated: bool,
    /// Generated trait bindings published by this entry.
    pub(crate) bindings: &'static [GeneratedBinding],
    /// Erased sync invoker, when the declaration emitted one.
    pub(crate) erased_invoker: Option<ErasedServiceInvoker>,
    /// Erased async invoker, when the declaration emitted one.
    pub(crate) erased_async_invoker: Option<ErasedAsyncServiceInvoker>,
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

    fn bindings(&self) -> &'static [GeneratedBinding] {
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

impl<T: ?Sized, I> ServiceDescriptor<T, I> {
    /// Attaches only the views emitted by the singleton declaration.
    #[doc(hidden)]
    pub const fn with_generated_bindings(mut self, bindings: &'static [GeneratedBinding]) -> Self {
        self.bindings = bindings;
        self
    }
}
