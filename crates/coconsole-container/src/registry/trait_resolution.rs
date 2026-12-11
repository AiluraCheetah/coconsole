//! Trait-binding resolution over the frozen registry: resolving a declared
//! trait key without naming the implementation or constructor.

use std::sync::Arc;

use crate::binding::failure::TraitResolveError;
use crate::binding::generated::{AsyncResolveBinding, ResolveBinding};

use super::entries::EntryPayload;
use super::errors::ResolveError;
use super::frozen::FrozenServices;

impl FrozenServices {
    /// Resolves a declared trait key without naming the implementation or constructor.
    pub fn resolve_singleton_trait<T: ?Sized + 'static>(
        &self,
        name: &'static str,
    ) -> Result<Arc<T>, TraitResolveError> {
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let EntryPayload::Binding(entry) = self.lookup(name)? else {
            return Err(ResolveError::TypeMismatch { name });
        };
        let resolve = entry
            .resolve
            .downcast_ref::<ResolveBinding<T>>()
            .ok_or(ResolveError::TypeMismatch { name })?;
        resolve(self)
    }

    /// Resolves a declared trait key asynchronously without naming the
    /// implementation or constructor.
    ///
    /// Dispatch follows the binding's registered resolver, not the
    /// trait object's written bounds: generated async bindings park
    /// waiters on a waker instead of blocking the polling thread. A
    /// binding without an async resolver runs its sync resolver inline
    /// on the polling thread (no async lease) and may block it.
    pub async fn resolve_singleton_trait_async<T: ?Sized + 'static>(
        &self,
        name: &'static str,
    ) -> Result<Arc<T>, TraitResolveError> {
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let EntryPayload::Binding(entry) = self.lookup(name)? else {
            return Err(ResolveError::TypeMismatch { name });
        };
        if let Some(resolve_async) = entry.resolve_async.downcast_ref::<AsyncResolveBinding<T>>() {
            return resolve_async(self).await;
        }
        let resolve = entry
            .resolve
            .downcast_ref::<ResolveBinding<T>>()
            .ok_or(ResolveError::TypeMismatch { name })?;
        // Manual sync bindings have no async resolver: run theirs directly.
        // Generated bindings always register one and never reach here.
        resolve(self)
    }
}
