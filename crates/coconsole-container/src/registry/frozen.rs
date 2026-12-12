//! The frozen registry: lookup and synchronous resolution over entries.

use std::any::TypeId;
use std::sync::{Arc, OnceLock};

use crate::TraitResolveError;
use crate::registry::graph;
use crate::registry::singleton_slot::resolve_singleton_cached;
use crate::registry::wait_edges::{Coordinator, ResolutionDepthGuard};
use crate::{
    ConstructorMode, EntryKind, ErasedInvokeError, ServiceDescriptor, ServiceIdentity,
    ServiceLifetime, erased_error::ErasedConstructorError,
};

use super::entries::{CheckedService, Entry, EntryPayload, ErasedInstance};
use super::errors::ResolveError;
use super::traits::{
    AsyncTransientConstructor, ServiceDescriptorMetadata, SyncTransientConstructor,
};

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
    /// Registered entries in registration order.
    pub(crate) entries: Vec<Entry>,
    /// Memoized `validate()` result.
    pub(crate) graph_validation: OnceLock<Result<(), graph::DependencyGraphError>>,
    /// Projected declared graph and its name index, built once on first
    /// validation use; immutable after freeze, so never invalidated.
    pub(crate) graph_cache: OnceLock<graph::GraphCache>,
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

    /// Entry payload by name, or [`ResolveError::Missing`].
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
        let (metadata, cache) = self.entry_shape(name, lifetime, require_sync, |metadata| {
            metadata
                .as_any()
                .downcast_ref::<ServiceDescriptor<T, I>>()
                .is_some()
        })?;
        let descriptor = metadata
            .as_any()
            .downcast_ref::<ServiceDescriptor<T, I>>()
            .ok_or(ResolveError::TypeMismatch { name })?;
        Ok((descriptor, cache))
    }

    /// Shared shape checks for one concrete entry: type test (caller),
    /// lifetime, then sync-mode when `require_sync`. Error precedence is
    /// lookup -> type -> lifetime -> mode.
    pub(crate) fn entry_shape<'a, E>(
        &'a self,
        name: &'static str,
        lifetime: ServiceLifetime,
        require_sync: bool,
        type_matches: impl Fn(&dyn ServiceDescriptorMetadata) -> bool,
    ) -> Result<(&'a dyn ServiceDescriptorMetadata, &'a ErasedInstance), ResolveError<E>> {
        let payload = self.lookup(name)?;
        let (metadata, cache) = match payload {
            EntryPayload::Service {
                metadata,
                singleton,
            } => (metadata.as_ref(), singleton),
            EntryPayload::Binding(_) => {
                return Err(ResolveError::TypeMismatch { name });
            }
        };
        if !type_matches(metadata) {
            return Err(ResolveError::TypeMismatch { name });
        }
        if metadata.lifetime() != lifetime {
            return Err(ResolveError::LifetimeMismatch {
                name,
                found: metadata.lifetime(),
            });
        }
        if require_sync && metadata.constructor_mode() != ConstructorMode::Sync {
            return Err(ResolveError::ModeMismatch {
                name,
                found: metadata.constructor_mode(),
            });
        }
        Ok((metadata, cache))
    }

    /// Resolves a synchronous transient service, constructing a new owned `T`.
    pub fn resolve_transient<T: 'static, I: SyncTransientConstructor<T> + 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<T, ResolveError<I::Error>> {
        let _depth_guard = depth_guard_or_cycle(identity.name())?;
        self.validate_graph()?;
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
        // Depth guard precedes the cache path, so reentrant resolution
        // cycles even on a cache hit.
        let _depth_guard = depth_guard_or_cycle(identity.name())?;
        self.validate_graph()?;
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
        self.validate_graph()?;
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
        self.validate_graph()?;
        let (metadata, cache) = self.erased_entry(identity, ServiceLifetime::Singleton, false)?;
        let name = identity.name();
        resolve_singleton_cached(&self.coordinator, name, cache, || {
            invoke_erased_value(metadata, self, name)
        })
    }

    /// Shared erased-entry checks: sync requires sync mode + sync invoker;
    /// async accepts either invoker mode.
    pub(crate) fn erased_entry<T: 'static>(
        &self,
        identity: ServiceIdentity<T>,
        lifetime: ServiceLifetime,
        asynchronous: bool,
    ) -> Result<
        (&dyn ServiceDescriptorMetadata, &ErasedInstance),
        ResolveError<ErasedConstructorError>,
    > {
        let name = identity.name();
        let (metadata, cache) = self.entry_shape(name, lifetime, !asynchronous, |metadata| {
            metadata.type_id() == TypeId::of::<T>()
        })?;
        // Async declarations without an async invoker may still resolve
        // through their sync invoker; the supported check decides.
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

    /// Registered service names in registration order.
    pub(crate) fn names(&self) -> Vec<&'static str> {
        self.entries.iter().map(|entry| entry.name).collect()
    }
}

impl FrozenServices {
    fn project_graph(&self) -> graph::DependencyGraph {
        let mut nodes = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            let metadata = entry.payload.metadata();
            let kind = match entry.payload {
                EntryPayload::Service { .. } => EntryKind::Service,
                EntryPayload::Binding(_) => EntryKind::Binding,
            };
            nodes.push(graph::DependencyNode {
                name: entry.name,
                type_id: metadata.type_id(),
                kind,
                lifetime: metadata.lifetime(),
                constructor_mode: metadata.constructor_mode(),
                dependencies: metadata.dependencies(),
                binding_target: metadata.binding_target(),
                generated: metadata.generated(),
            });
        }
        graph::DependencyGraph::from_nodes(nodes)
    }

    /// The immutable projected graph and its name index, built once on
    /// first use and reused by every later validation. Entries cannot
    /// change after freeze, so the projection never invalidates.
    fn graph_cache(&self) -> &graph::GraphCache {
        self.graph_cache
            .get_or_init(|| graph::GraphCache::new(self.project_graph()))
    }

    /// Projects the frozen declared dependency graph without constructing services.
    pub fn dependency_graph(&self) -> graph::DependencyGraph {
        self.graph_cache().graph.clone()
    }

    /// Validates the declared graph, mapping failure to [`ResolveError::Graph`].
    pub(crate) fn validate_graph<E>(&self) -> Result<(), ResolveError<E>> {
        self.validate()
            .map_err(|error| ResolveError::Graph { error })
    }

    /// Validates the declared dependency graph without constructing services.
    ///
    /// The graph is immutable after freeze, so the result is memoized on
    /// first use and reused by every later validation. Resolution paths
    /// still check it before any lookup (including warm cache reads), so
    /// an invalid graph keeps returning the same error.
    pub fn validate(&self) -> Result<(), graph::DependencyGraphError> {
        self.graph_validation
            .get_or_init(|| {
                let cache = self.graph_cache();
                graph::validate_indexed(cache.graph.nodes(), &cache.index)
            })
            .clone()
    }

    /// Validates the dependencies reachable from a synchronous handler
    /// declared by `roots`, without constructing any service.
    ///
    /// The diagnostic path starts at the handler name and continues
    /// through the dependency chain to the async service. The projected
    /// graph and its index are built once per registry and reused.
    pub fn validate_sync_handler(
        &self,
        handler: &'static str,
        roots: &[&'static str],
    ) -> Result<(), graph::DependencyGraphError> {
        let cache = self.graph_cache();
        graph::validate_sync_handler_indexed(handler, roots, cache.graph.nodes(), &cache.index)
    }
}

/// Maps one erased invocation outcome to the typed resolution result.
pub(crate) fn erased_outcome<T: 'static>(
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
pub(crate) fn depth_guard_or_cycle<E>(
    name: &'static str,
) -> Result<ResolutionDepthGuard, ResolveError<E>> {
    ResolutionDepthGuard::enter().ok_or_else(|| ResolveError::Graph {
        error: graph::DependencyGraphError::Cycle { path: vec![name] },
    })
}

/// Runs the descriptor's erased invoker and downcasts the result to `T`.
pub(crate) fn invoke_erased_value<T: 'static>(
    metadata: &dyn ServiceDescriptorMetadata,
    services: &FrozenServices,
    name: &'static str,
) -> Result<T, ResolveError<ErasedConstructorError>> {
    erased_outcome(metadata.invoke_erased(services), name)
}

/// Optional resolution: absence of the requested key is `Ok(None)`;
/// every other failure is preserved unchanged.
impl FrozenServices {
    /// Optional synchronous transient; `Ok(None)` only when unregistered.
    pub fn resolve_optional_transient<T: 'static, I: SyncTransientConstructor<T> + 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<T>, ResolveError<I::Error>> {
        optional(self.resolve_transient::<T, I>(identity))
    }

    /// Optional synchronous singleton; `Ok(None)` only when unregistered.
    pub fn resolve_optional_singleton<
        T: 'static + Send + Sync,
        I: SyncTransientConstructor<T> + 'static,
    >(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<Arc<T>>, ResolveError<I::Error>> {
        optional(self.resolve_singleton::<T, I>(identity))
    }
    /// Optional erased synchronous transient; `Ok(None)` only when unregistered.
    pub fn resolve_optional_transient_erased<T: 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<T>, ResolveError<ErasedConstructorError>> {
        optional(self.resolve_transient_erased(identity))
    }

    /// Optional erased synchronous singleton; `Ok(None)` only when unregistered.
    pub fn resolve_optional_singleton_erased<T: 'static + Send + Sync>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<Arc<T>>, ResolveError<ErasedConstructorError>> {
        optional(self.resolve_singleton_erased(identity))
    }

    /// Optional trait singleton; `Ok(None)` only when unregistered.
    pub fn resolve_optional_singleton_trait<T: ?Sized + 'static>(
        &self,
        name: &'static str,
    ) -> Result<Option<Arc<T>>, TraitResolveError> {
        optional(self.resolve_singleton_trait(name))
    }

    /// Optional asynchronous resolution; `Ok(None)` only when unregistered.
    pub async fn resolve_optional_transient_async<
        T: 'static,
        I: AsyncTransientConstructor<T> + 'static,
    >(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<T>, ResolveError<I::Error>> {
        optional(self.resolve_transient_async::<T, I>(identity).await)
    }

    /// Optional asynchronous resolution; `Ok(None)` only when unregistered.
    pub async fn resolve_optional_singleton_async<
        T: 'static + Send + Sync,
        I: AsyncTransientConstructor<T> + 'static + Sync,
    >(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<Arc<T>>, ResolveError<I::Error>> {
        optional(self.resolve_singleton_async::<T, I>(identity).await)
    }

    /// Optional asynchronous resolution; `Ok(None)` only when unregistered.
    pub async fn resolve_optional_transient_erased_async<T: 'static>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<T>, ResolveError<ErasedConstructorError>> {
        optional(self.resolve_transient_erased_async(identity).await)
    }

    /// Optional asynchronous resolution; `Ok(None)` only when unregistered.
    pub async fn resolve_optional_singleton_erased_async<T: 'static + Send + Sync>(
        &self,
        identity: ServiceIdentity<T>,
    ) -> Result<Option<Arc<T>>, ResolveError<ErasedConstructorError>> {
        optional(self.resolve_singleton_erased_async(identity).await)
    }

    /// Optional asynchronous resolution; `Ok(None)` only when unregistered.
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
