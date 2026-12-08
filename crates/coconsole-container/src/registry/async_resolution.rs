//! Asynchronous entry points of [`FrozenServices`].
//!
//! These methods live beside `registry` (as its `async_resolution`
//! submodule) rather than inside it, keeping each module under the
//! code-analysis size gate; the inherent impl is unchanged.

use std::future::Future;
use std::sync::Arc;
use std::task::Poll;

use super::{
    AsyncTransientConstructor, FrozenServices, ResolveError, ServiceDescriptorMetadata,
    erased_outcome, invoke_erased_value,
};
use crate::graph;
use crate::singleton_slot::resolve_singleton_async_cached;
use crate::wait_edges::ResolutionDepthGuard;
use crate::{
    ConstructorMode, ServiceIdentity, ServiceLifetime, erased_error::ErasedConstructorError,
};

impl FrozenServices {
    /// Resolves an asynchronous transient service, constructing a new owned `T`.
    pub async fn resolve_transient_async<T: 'static, I: AsyncTransientConstructor<T> + 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<T, ResolveError<I::Error>> {
        poll_depth_guarded(identity.name(), async move {
            self.validate()
                .map_err(|error| ResolveError::Graph { error })?;
            let (descriptor, _) =
                self.checked::<T, I, I::Error>(identity, ServiceLifetime::Transient, false)?;
            descriptor
                .invocation()
                .as_inner()
                .call(self)
                .await
                .map_err(I::into_resolve_error)
        })
        .await
    }

    /// Resolves an asynchronous singleton, returning a shared `Arc<T>`.
    pub async fn resolve_singleton_async<
        T: 'static + Send + Sync,
        I: AsyncTransientConstructor<T> + 'static + Sync,
    >(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Arc<T>, ResolveError<I::Error>> {
        let name = identity.name();
        poll_depth_guarded(name, async move {
            self.validate()
                .map_err(|error| ResolveError::Graph { error })?;
            let (descriptor, cache) =
                self.checked::<T, I, I::Error>(identity, ServiceLifetime::Singleton, false)?;
            let build = move || {
                let invocation = descriptor.invocation().as_inner().call(self);
                async move { invocation.await.map_err(I::into_resolve_error) }
            };
            resolve_singleton_async_cached(&self.coordinator, name, cache, build).await
        })
        .await
    }

    /// Async erased transient. See [`resolve_transient_async`](Self::resolve_transient_async).
    pub async fn resolve_transient_erased_async<T: 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<T, ResolveError<ErasedConstructorError>> {
        poll_depth_guarded(identity.name(), async move {
            self.validate()
                .map_err(|error| ResolveError::Graph { error })?;
            let (metadata, _) = self.erased_entry(identity, ServiceLifetime::Transient, true)?;
            invoke_erased_async_value(metadata, self, identity.name()).await
        })
        .await
    }

    /// Async erased singleton. See [`resolve_singleton_async`](Self::resolve_singleton_async).
    pub async fn resolve_singleton_erased_async<T: 'static + Send + Sync>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Arc<T>, ResolveError<ErasedConstructorError>> {
        let name = identity.name();
        poll_depth_guarded(name, async move {
            self.validate()
                .map_err(|error| ResolveError::Graph { error })?;
            let (metadata, cache) =
                self.erased_entry(identity, ServiceLifetime::Singleton, true)?;
            let build = move || invoke_erased_async_value(metadata, self, name);
            resolve_singleton_async_cached(&self.coordinator, name, cache, build).await
        })
        .await
    }
}

/// Poll-scoped depth accounting for async resolution: the guard is entered
/// on each poll and dropped when the poll returns, so thread-local depth
/// never leaks across awaits or thread migration. Nested polls made while
/// an outer guard is installed still accumulate.
fn poll_depth_guarded<'a, T, E, F>(
    name: &'static str,
    fut: F,
) -> impl Future<Output = Result<T, ResolveError<E>>> + Send + 'a
where
    F: Future<Output = Result<T, ResolveError<E>>> + Send + 'a,
{
    let mut fut = Box::pin(fut);
    std::future::poll_fn(move |cx| {
        let Some(_guard) = ResolutionDepthGuard::enter() else {
            return Poll::Ready(Err(ResolveError::Graph {
                error: graph::DependencyGraphError::Cycle { path: vec![name] },
            }));
        };
        fut.as_mut().poll(cx)
    })
}

/// Asynchronous counterpart of [`invoke_erased_value`]: an asynchronous
async fn invoke_erased_async_value<T: 'static>(
    metadata: &dyn ServiceDescriptorMetadata,
    services: &FrozenServices,
    name: &'static str,
) -> Result<T, ResolveError<ErasedConstructorError>> {
    if metadata.supports_erased_async_invoker() {
        erased_outcome(metadata.invoke_erased_async(services).await, name)
    } else if metadata.constructor_mode() == ConstructorMode::Sync {
        invoke_erased_value(metadata, services, name)
    } else {
        // An async declaration with no async invoker must not silently run
        // through a synchronous invoker: report the mode mismatch instead.
        Err(ResolveError::ModeMismatch {
            name,
            found: ConstructorMode::Async,
        })
    }
}
