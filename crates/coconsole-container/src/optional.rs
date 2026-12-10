//! Optional requests preserve every error except absence of the requested key.

use std::sync::Arc;

use crate::{
    AsyncTransientConstructor, ErasedConstructorError, FrozenServices, ResolveError,
    ServiceIdentity, SyncTransientConstructor, TraitResolveError,
};

impl FrozenServices {
    /// Resolves an optional synchronous transient as a fresh owned value.
    ///
    /// Returns `Ok(None)` only when the requested key is not registered.
    /// A registered service's validation and construction errors are unchanged.
    pub fn resolve_optional_transient<T: 'static, I: SyncTransientConstructor<T> + 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<T>, ResolveError<I::Error>> {
        optional(self.resolve_transient::<T, I>(identity))
    }

    /// Resolves an optional synchronous singleton as a shared handle.
    ///
    /// Returns `Ok(None)` only when the requested key is not registered.
    /// A registered service uses the same cache and error path as required resolution.
    pub fn resolve_optional_singleton<
        T: 'static + Send + Sync,
        I: SyncTransientConstructor<T> + 'static,
    >(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<Arc<T>>, ResolveError<I::Error>> {
        optional(self.resolve_singleton::<T, I>(identity))
    }
    /// Resolves an optional synchronous transient without naming its
    /// invocation shape.
    ///
    /// Returns `Ok(None)` only when the requested key is not registered.
    pub fn resolve_optional_transient_erased<T: 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<T>, ResolveError<ErasedConstructorError>> {
        optional(self.resolve_transient_erased(identity))
    }

    /// Resolves an optional synchronous singleton without naming its
    /// invocation shape.
    ///
    /// Returns `Ok(None)` only when the requested key is not registered.
    pub fn resolve_optional_singleton_erased<T: 'static + Send + Sync>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<Arc<T>>, ResolveError<ErasedConstructorError>> {
        optional(self.resolve_singleton_erased(identity))
    }

    /// Resolves a shared trait key, treating only an unregistered key as absent.
    pub fn resolve_optional_singleton_trait<T: ?Sized + 'static>(
        &self,
        name: &'static str,
    ) -> Result<Option<Arc<T>>, TraitResolveError> {
        optional(self.resolve_singleton_trait(name))
    }

    /// Resolves an optional asynchronous transient as a fresh owned value.
    ///
    /// Returns `Ok(None)` only when the requested key is not registered.
    /// A registered service's validation and construction errors are unchanged.
    pub async fn resolve_optional_transient_async<
        T: 'static,
        I: AsyncTransientConstructor<T> + 'static,
    >(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<T>, ResolveError<I::Error>> {
        optional(self.resolve_transient_async::<T, I>(identity).await)
    }

    /// Resolves an optional asynchronous singleton as a shared handle.
    ///
    /// Returns `Ok(None)` only when the requested key is not registered.
    /// A registered service uses the same cache and error path as required resolution.
    pub async fn resolve_optional_singleton_async<
        T: 'static + Send + Sync,
        I: AsyncTransientConstructor<T> + 'static + Sync,
    >(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<Arc<T>>, ResolveError<I::Error>> {
        optional(self.resolve_singleton_async::<T, I>(identity).await)
    }

    /// Resolves an optional asynchronous transient without naming its
    /// invocation shape.
    ///
    /// Returns `Ok(None)` only when the requested key is not registered.
    pub async fn resolve_optional_transient_erased_async<T: 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<T>, ResolveError<ErasedConstructorError>> {
        optional(self.resolve_transient_erased_async(identity).await)
    }

    /// Resolves an optional asynchronous singleton without naming its
    /// invocation shape.
    ///
    /// Returns `Ok(None)` only when the requested key is not registered.
    pub async fn resolve_optional_singleton_erased_async<T: 'static + Send + Sync>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<Arc<T>>, ResolveError<ErasedConstructorError>> {
        optional(self.resolve_singleton_erased_async(identity).await)
    }

    /// Resolves a shared trait key asynchronously, treating only an
    /// unregistered key as absent.
    pub async fn resolve_optional_singleton_trait_async<T: ?Sized + 'static>(
        &self,
        name: &'static str,
    ) -> Result<Option<Arc<T>>, TraitResolveError> {
        optional(self.resolve_singleton_trait_async(name).await)
    }
}

fn optional<T, E>(result: Result<T, ResolveError<E>>) -> Result<Option<T>, ResolveError<E>> {
    match result {
        Err(ResolveError::Missing { .. }) => Ok(None),
        other => other.map(Some),
    }
}
