//! Optional requests preserve every error except absence of the requested key.

use std::sync::Arc;

use crate::{
    ErasedConstructorError, FrozenServices, ResolveError, ServiceIdentity,
    SyncTransientConstructor, TraitResolveError,
};

impl FrozenServices {
    /// Resolve an optional synchronous transient as a fresh owned value.
    ///
    /// Returns `Ok(None)` only when the requested key is not registered.
    /// A registered service's validation and construction errors are unchanged.
    pub fn resolve_optional_transient<T: 'static, I: SyncTransientConstructor<T> + 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<T>, ResolveError<I::Error>> {
        optional(self.resolve_transient::<T, I>(identity))
    }

    /// Resolve an optional synchronous singleton as a shared handle.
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
    /// Resolve an optional synchronous transient without naming its
    /// invocation shape.
    ///
    /// Returns `Ok(None)` only when the requested key is not registered.
    pub fn resolve_optional_transient_erased<T: 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<T>, ResolveError<ErasedConstructorError>> {
        optional(self.resolve_transient_erased(identity))
    }

    /// Resolve an optional synchronous singleton without naming its
    /// invocation shape.
    ///
    /// Returns `Ok(None)` only when the requested key is not registered.
    pub fn resolve_optional_singleton_erased<T: 'static + Send + Sync>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<Arc<T>>, ResolveError<ErasedConstructorError>> {
        optional(self.resolve_singleton_erased(identity))
    }

    /// Resolve a shared trait key, treating only an unregistered key as absent.
    pub fn resolve_optional_singleton_trait<T: ?Sized + 'static>(
        &self,
        name: &'static str,
    ) -> Result<Option<Arc<T>>, TraitResolveError> {
        optional(self.resolve_singleton_trait(name))
    }
}

fn optional<T, E>(result: Result<T, ResolveError<E>>) -> Result<Option<T>, ResolveError<E>> {
    match result {
        Err(ResolveError::Missing { .. }) => Ok(None),
        other => other.map(Some),
    }
}
