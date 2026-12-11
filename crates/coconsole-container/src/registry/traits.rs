//! Descriptor metadata and constructor contracts shared by the registry.

use std::any::TypeId;
use std::future::Future;
use std::pin::Pin;

use crate::binding::generated::GeneratedBinding;

use super::errors::ResolveError;
use crate::{
    ConstructorMode, DependencyRequest, ErasedInvokeError, FrozenServices, ServiceLifetime,
};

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
    fn bindings(&self) -> &'static [GeneratedBinding];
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
