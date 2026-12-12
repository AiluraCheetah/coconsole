//! Declared-graph validation: projection from the frozen registry, cycle
//! detection over declared edges, and sync-handler mode checks.

use std::any::TypeId;

use super::{GraphCache, NodeIndex, build_node_index};
use crate::ResolveError;
use crate::{
    DependencyGraph, DependencyGraphError, DependencyNode, EntryKind, EntryPayload, FrozenServices,
};

impl FrozenServices {
    fn project_graph(&self) -> DependencyGraph {
        let mut nodes = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            let metadata = entry.payload.metadata();
            let kind = match entry.payload {
                EntryPayload::Service { .. } => EntryKind::Service,
                EntryPayload::Binding(_) => EntryKind::Binding,
            };
            nodes.push(DependencyNode {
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
        DependencyGraph { nodes }
    }

    /// The immutable projected graph and its name index, built once on
    /// first use and reused by every later validation. Entries cannot
    /// change after freeze, so the projection never invalidates.
    fn graph_cache(&self) -> &GraphCache {
        self.graph_cache
            .get_or_init(|| GraphCache::new(self.project_graph()))
    }

    /// Projects the frozen declared dependency graph without constructing services.
    pub fn dependency_graph(&self) -> DependencyGraph {
        self.graph_cache().graph.clone()
    }
}

/// Node registered under `name`, if any. Later duplicate names win, as
/// they did in the collected map this index replaces.
fn node_at<'a>(
    nodes: &'a [DependencyNode],
    index: &NodeIndex,
    name: &str,
) -> Option<&'a DependencyNode> {
    index.get(name).map(|&position| &nodes[position])
}

/// Registered successors of `node`, iterated without collecting them:
/// declared dependency targets in order, then the concrete binding
/// target, if any. Unregistered targets are skipped, as before.
fn successors<'a>(
    node: &'a DependencyNode,
    nodes: &'a [DependencyNode],
    index: &'a NodeIndex,
) -> impl Iterator<Item = &'a DependencyNode> + 'a {
    node.dependencies
        .iter()
        .filter_map(move |dep| node_at(nodes, index, dep.identity().name()))
        .chain(
            node.binding_target
                .and_then(|name| node_at(nodes, index, name)),
        )
}

impl DependencyGraph {
    /// Validates the declared graph without constructing services.
    pub fn validate(&self) -> Result<(), DependencyGraphError> {
        validate_indexed(&self.nodes, &build_node_index(&self.nodes))
    }

    /// Validates the dependencies reachable from a synchronous handler
    /// without constructing services.
    ///
    /// Each root is one injected handler dependency identity, examined in
    /// declaration order. A root whose registered constructor is async, or
    /// a sync dependency chain from a root to an async service (following
    /// binding targets), is rejected with the handler name prepended to
    /// the dependency path. Roots with no registered node are left to
    /// resolution, which reports the missing registration.
    pub fn validate_sync_handler(
        &self,
        handler: &'static str,
        roots: &[&'static str],
    ) -> Result<(), DependencyGraphError> {
        validate_sync_handler_indexed(handler, roots, &self.nodes, &build_node_index(&self.nodes))
    }
}

/// Graph validation over an explicit name index, so a caller retaining
/// one immutable graph builds the index only once.
fn validate_indexed(
    nodes: &[DependencyNode],
    index: &NodeIndex,
) -> Result<(), DependencyGraphError> {
    for node in nodes {
        for dep in node.dependencies {
            let target_name = dep.identity().name();
            let Some(target) = node_at(nodes, index, target_name) else {
                if dep.kind() == crate::DependencyKind::Required {
                    return Err(DependencyGraphError::MissingRequired {
                        service: node.name,
                        dependency: target_name,
                    });
                }
                continue;
            };

            let legacy_unknown = dep.ownership() == crate::DependencyOwnership::Unknown
                && dep.type_id() == TypeId::of::<crate::UnknownDependency>();
            if !legacy_unknown && dep.type_id() != target.type_id {
                return Err(DependencyGraphError::TypeMismatch {
                    service: node.name,
                    dependency: target_name,
                    expected: dep.type_id(),
                    found: target.type_id,
                });
            }

            let expected = match dep.ownership() {
                crate::DependencyOwnership::Shared => Some(crate::ServiceLifetime::Singleton),
                crate::DependencyOwnership::Owned => Some(crate::ServiceLifetime::Transient),
                crate::DependencyOwnership::Unknown => None,
            };
            if let Some(expected) = expected
                && target.lifetime != expected
            {
                return Err(DependencyGraphError::OwnershipMismatch {
                    service: node.name,
                    dependency: target_name,
                    requested: dep.ownership(),
                    found: target.lifetime,
                });
            }
        }
    }

    for root in nodes {
        if root.constructor_mode != crate::ConstructorMode::Sync {
            continue;
        }
        if let Some(path) = sync_async_path(root, nodes, index) {
            return Err(DependencyGraphError::SyncAsyncIncompatibility { path });
        }
    }

    if let Some(path) = declared_cycle_path(nodes, index) {
        return Err(DependencyGraphError::Cycle { path });
    }

    Ok(())
}

fn validate_sync_handler_indexed(
    handler: &'static str,
    roots: &[&'static str],
    nodes: &[DependencyNode],
    index: &NodeIndex,
) -> Result<(), DependencyGraphError> {
    for root_name in roots {
        let Some(root) = node_at(nodes, index, root_name) else {
            continue;
        };
        if root.constructor_mode == crate::ConstructorMode::Async {
            return Err(DependencyGraphError::SyncAsyncIncompatibility {
                path: vec![handler, root.name],
            });
        }
        if let Some(mut path) = sync_async_path(root, nodes, index) {
            let mut handler_path = Vec::with_capacity(path.len() + 1);
            handler_path.push(handler);
            handler_path.append(&mut path);
            return Err(DependencyGraphError::SyncAsyncIncompatibility { path: handler_path });
        }
    }

    Ok(())
}

/// First declared path from `root` to a non-sync node, if any.
fn sync_async_path(
    root: &DependencyNode,
    nodes: &[DependencyNode],
    index: &NodeIndex,
) -> Option<Vec<&'static str>> {
    use std::collections::BTreeSet;
    fn dfs(
        current: &DependencyNode,
        nodes: &[DependencyNode],
        index: &NodeIndex,
        visited: &mut BTreeSet<&'static str>,
        path: &mut Vec<&'static str>,
    ) -> bool {
        if !visited.insert(current.name) {
            return false;
        }
        for target in successors(current, nodes, index) {
            if target.constructor_mode == crate::ConstructorMode::Async {
                path.push(target.name);
                return true;
            }
            if target.constructor_mode == crate::ConstructorMode::Sync {
                path.push(target.name);
                if dfs(target, nodes, index, visited, path) {
                    return true;
                }
                path.pop();
            }
        }
        false
    }

    let mut visited = BTreeSet::new();
    let mut path = vec![root.name];
    if dfs(root, nodes, index, &mut visited, &mut path) {
        Some(path)
    } else {
        None
    }
}

impl crate::FrozenServices {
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
    pub fn validate(&self) -> Result<(), DependencyGraphError> {
        self.graph_validation
            .get_or_init(|| {
                let cache = self.graph_cache();
                validate_indexed(cache.graph.nodes(), &cache.index)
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
    ) -> Result<(), DependencyGraphError> {
        let cache = self.graph_cache();
        validate_sync_handler_indexed(handler, roots, cache.graph.nodes(), &cache.index)
    }
}

/// First declared cycle through the node edges, as a name path, if any.
fn declared_cycle_path(nodes: &[DependencyNode], index: &NodeIndex) -> Option<Vec<&'static str>> {
    use std::collections::BTreeMap;
    // 0 = unvisited, 1 = visiting, 2 = done.
    let mut color: BTreeMap<&'static str, u8> = BTreeMap::new();
    let mut stack: Vec<&'static str> = Vec::new();

    fn dfs(
        current: &'static str,
        nodes: &[DependencyNode],
        index: &NodeIndex,
        color: &mut BTreeMap<&'static str, u8>,
        stack: &mut Vec<&'static str>,
    ) -> Option<Vec<&'static str>> {
        color.insert(current, 1);
        stack.push(current);
        if let Some(node) = node_at(nodes, index, current) {
            for target_node in successors(node, nodes, index) {
                let target = target_node.name;
                match color.get(target).copied().unwrap_or(0) {
                    0 => {
                        if let Some(cycle) = dfs(target, nodes, index, color, stack) {
                            return Some(cycle);
                        }
                    }
                    1 => {
                        let idx = stack.iter().position(|&n| n == target).unwrap_or(0);
                        let mut cycle = stack[idx..].to_vec();
                        cycle.push(target);
                        return Some(cycle);
                    }
                    _ => {}
                }
            }
        }
        stack.pop();
        color.insert(current, 2);
        None
    }

    for key in index.keys().copied() {
        if color.get(key).copied().unwrap_or(0) == 0
            && let Some(cycle) = dfs(key, nodes, index, &mut color, &mut stack)
        {
            return Some(cycle);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ConstructorMode, DependencyRequest, ServiceLifetime};

    fn node(
        name: &'static str,
        dependencies: &'static [DependencyRequest],
        binding_target: Option<&'static str>,
    ) -> DependencyNode {
        DependencyNode {
            name,
            type_id: TypeId::of::<u32>(),
            kind: EntryKind::Binding,
            lifetime: ServiceLifetime::Singleton,
            constructor_mode: ConstructorMode::Sync,
            dependencies,
            binding_target,
            generated: true,
        }
    }

    #[test]
    fn declared_cycles_through_both_edge_kinds_are_reported() {
        // Binding edges.
        let binding_cycle = [node("a", &[], Some("b")), node("b", &[], Some("a"))];
        assert_eq!(
            declared_cycle_path(&binding_cycle, &build_node_index(&binding_cycle)),
            Some(vec!["a", "b", "a"])
        );

        // Declared dependency edges.
        const A_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
            crate::ServiceIdentityRef::new("b"),
            TypeId::of::<u32>(),
            crate::DependencyOwnership::Shared,
        )];
        const B_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
            crate::ServiceIdentityRef::new("a"),
            TypeId::of::<u32>(),
            crate::DependencyOwnership::Shared,
        )];
        let declared_cycle = [node("a", A_DEPS, None), node("b", B_DEPS, None)];
        assert_eq!(
            declared_cycle_path(&declared_cycle, &build_node_index(&declared_cycle)),
            Some(vec!["a", "b", "a"])
        );
    }
}
