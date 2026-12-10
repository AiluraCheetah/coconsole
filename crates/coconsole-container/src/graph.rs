//! Static projection of frozen service descriptors.

use std::any::TypeId;

use crate::{
    ConstructorMode, DependencyRequest, EntryKind, EntryPayload, FrozenServices, ServiceLifetime,
};

/// A node in the statically projected dependency graph.
#[derive(Clone, Copy, Debug)]
pub struct DependencyNode {
    /// Stable service or binding identity.
    pub name: &'static str,
    /// Type identity of the declared service or trait view.
    pub type_id: TypeId,
    /// Whether this entry is a concrete service or a generated view.
    pub kind: EntryKind,
    /// Declared lifetime.
    pub lifetime: ServiceLifetime,
    /// Declared constructor mode.
    pub constructor_mode: ConstructorMode,
    /// Ordered dependency requests as declared.
    pub dependencies: &'static [DependencyRequest],
    /// Concrete service targeted by a generated binding.
    pub binding_target: Option<&'static str>,
    /// Whether the entry was produced by a service declaration macro.
    pub generated: bool,
}

impl PartialEq for DependencyNode {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.type_id == other.type_id
            && self.kind == other.kind
            && self.lifetime == other.lifetime
            && self.constructor_mode == other.constructor_mode
            && self.dependencies == other.dependencies
            && self.binding_target == other.binding_target
            && self.generated == other.generated
    }
}

impl Eq for DependencyNode {}

/// A parser-neutral projection of the frozen declared dependency graph.
#[derive(Clone, Debug)]
pub struct DependencyGraph {
    nodes: Vec<DependencyNode>,
}

impl DependencyGraph {
    pub fn nodes(&self) -> &[DependencyNode] {
        &self.nodes
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, DependencyNode> {
        self.nodes.iter()
    }
}

impl std::ops::Deref for DependencyGraph {
    type Target = [DependencyNode];

    fn deref(&self) -> &Self::Target {
        &self.nodes
    }
}

impl FrozenServices {
    /// Projects the frozen declared dependency graph without constructing services.
    pub fn dependency_graph(&self) -> DependencyGraph {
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
}

/// Error returned when a declared dependency graph is invalid.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DependencyGraphError {
    /// A required dependency target is not registered.
    MissingRequired {
        /// Service declaring the dependency.
        service: &'static str,
        /// Missing dependency identity.
        dependency: &'static str,
    },
    /// A registered dependency target has an incompatible type identity.
    TypeMismatch {
        /// Service declaring the dependency.
        service: &'static str,
        /// Dependency identity.
        dependency: &'static str,
        /// Type identity expected by the request.
        expected: TypeId,
        /// Type identity provided by the registered target.
        found: TypeId,
    },
    /// A registered dependency target has an incompatible ownership/lifetime.
    OwnershipMismatch {
        /// Service declaring the dependency.
        service: &'static str,
        /// Dependency identity.
        dependency: &'static str,
        /// Ownership requested by the dependency.
        requested: crate::DependencyOwnership,
        /// Lifetime of the registered target.
        found: crate::ServiceLifetime,
    },
    /// A synchronous service transitively depends on an asynchronous service.
    SyncAsyncIncompatibility {
        /// Deterministic path from the synchronous root to the async target.
        path: Vec<&'static str>,
    },
    /// A declared dependency cycle.
    Cycle {
        /// Deterministic path around the cycle.
        path: Vec<&'static str>,
    },
}

impl core::fmt::Display for DependencyGraphError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::MissingRequired {
                service,
                dependency,
            } => {
                write!(
                    formatter,
                    "service '{service}' requires missing dependency '{dependency}'"
                )
            }
            Self::TypeMismatch {
                service,
                dependency,
                expected,
                found,
            } => write!(
                formatter,
                "service '{service}' dependency '{dependency}' type mismatch: expected {expected:?}, found {found:?}"
            ),
            Self::OwnershipMismatch {
                service,
                dependency,
                requested,
                found,
            } => write!(
                formatter,
                "service '{service}' dependency '{dependency}' ownership mismatch: requested {requested:?}, target lifetime {found:?}"
            ),
            Self::SyncAsyncIncompatibility { path } => {
                write!(
                    formatter,
                    "synchronous dependency chain is incompatible with async: {}",
                    path.join(" -> ")
                )
            }
            Self::Cycle { path } => {
                write!(formatter, "dependency cycle: {}", path.join(" -> "))
            }
        }
    }
}

impl std::error::Error for DependencyGraphError {}

impl DependencyGraph {
    /// Validates the declared graph without constructing services.
    pub fn validate(&self) -> Result<(), DependencyGraphError> {
        // The code maps each node name to its node.
        use std::collections::BTreeMap;
        let mut nodes: BTreeMap<&'static str, &DependencyNode> = BTreeMap::new();
        for node in &self.nodes {
            nodes.insert(node.name, node);
        }

        // This section checks that required targets exist and that type and
        // ownership are compatible.
        for node in &self.nodes {
            for dep in node.dependencies {
                let target_name = dep.identity().name();
                let Some(target) = nodes.get(target_name).copied() else {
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

                match dep.ownership() {
                    crate::DependencyOwnership::Shared => {
                        if target.lifetime != crate::ServiceLifetime::Singleton {
                            return Err(DependencyGraphError::OwnershipMismatch {
                                service: node.name,
                                dependency: target_name,
                                requested: dep.ownership(),
                                found: target.lifetime,
                            });
                        }
                    }
                    crate::DependencyOwnership::Owned => {
                        if target.lifetime != crate::ServiceLifetime::Transient {
                            return Err(DependencyGraphError::OwnershipMismatch {
                                service: node.name,
                                dependency: target_name,
                                requested: dep.ownership(),
                                found: target.lifetime,
                            });
                        }
                    }
                    crate::DependencyOwnership::Unknown => {}
                }
            }
        }

        // This section checks for transitive sync-to-async incompatibility.
        for root in &self.nodes {
            if root.constructor_mode != crate::ConstructorMode::Sync {
                continue;
            }
            if let Some(path) = sync_async_path(root, &nodes) {
                return Err(DependencyGraphError::SyncAsyncIncompatibility { path });
            }
        }

        // This section checks for declared dependency cycles.
        if let Some(path) = declared_cycle_path(&nodes) {
            return Err(DependencyGraphError::Cycle { path });
        }

        Ok(())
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
        use std::collections::BTreeMap;
        let mut nodes: BTreeMap<&'static str, &DependencyNode> = BTreeMap::new();
        for node in &self.nodes {
            nodes.insert(node.name, node);
        }

        for root_name in roots {
            let Some(root) = nodes.get(root_name).copied() else {
                continue;
            };
            if root.constructor_mode == crate::ConstructorMode::Async {
                return Err(DependencyGraphError::SyncAsyncIncompatibility {
                    path: vec![handler, root.name],
                });
            }
            if let Some(mut path) = sync_async_path(root, &nodes) {
                let mut handler_path = Vec::with_capacity(path.len() + 1);
                handler_path.push(handler);
                handler_path.append(&mut path);
                return Err(DependencyGraphError::SyncAsyncIncompatibility { path: handler_path });
            }
        }

        Ok(())
    }
}

fn sync_async_path(
    root: &DependencyNode,
    nodes: &std::collections::BTreeMap<&'static str, &DependencyNode>,
) -> Option<Vec<&'static str>> {
    use std::collections::BTreeSet;
    fn dfs(
        current: &DependencyNode,
        nodes: &std::collections::BTreeMap<&'static str, &DependencyNode>,
        visited: &mut BTreeSet<&'static str>,
        path: &mut Vec<&'static str>,
    ) -> bool {
        if !visited.insert(current.name) {
            return false;
        }
        for dep in current.dependencies {
            let Some(target) = nodes.get(dep.identity().name()).copied() else {
                continue;
            };
            if target.constructor_mode == crate::ConstructorMode::Async {
                path.push(target.name);
                return true;
            }
            if target.constructor_mode == crate::ConstructorMode::Sync {
                path.push(target.name);
                if dfs(target, nodes, visited, path) {
                    return true;
                }
                path.pop();
            }
        }
        // The traversal follows declared alias (binding) edges as well.
        if let Some(target_name) = current.binding_target
            && let Some(target) = nodes.get(target_name).copied()
        {
            if target.constructor_mode == crate::ConstructorMode::Async {
                path.push(target.name);
                return true;
            }
            if target.constructor_mode == crate::ConstructorMode::Sync {
                path.push(target.name);
                if dfs(target, nodes, visited, path) {
                    return true;
                }
                path.pop();
            }
        }
        false
    }

    let mut visited = BTreeSet::new();
    let mut path = vec![root.name];
    if dfs(root, nodes, &mut visited, &mut path) {
        Some(path)
    } else {
        None
    }
}

impl crate::FrozenServices {
    /// Validates the declared dependency graph without constructing services.
    ///
    /// The graph is immutable after freeze, so the result is memoized on
    /// first use and reused by every later validation. Resolution paths
    /// still check it before any lookup (including warm cache reads), so
    /// an invalid graph keeps returning the same error.
    pub fn validate(&self) -> Result<(), DependencyGraphError> {
        self.graph_validation
            .get_or_init(|| self.dependency_graph().validate())
            .clone()
    }

    /// Validates the dependencies reachable from a synchronous handler
    /// declared by `roots`, without constructing any service.
    ///
    /// The diagnostic path starts at the handler name and continues
    /// through the dependency chain to the async service.
    pub fn validate_sync_handler(
        &self,
        handler: &'static str,
        roots: &[&'static str],
    ) -> Result<(), DependencyGraphError> {
        self.dependency_graph()
            .validate_sync_handler(handler, roots)
    }
}

fn declared_cycle_path(
    nodes: &std::collections::BTreeMap<&'static str, &DependencyNode>,
) -> Option<Vec<&'static str>> {
    use std::collections::BTreeMap;
    // The color codes are 0 for unvisited, 1 for visiting, and 2 for done.
    let mut color: BTreeMap<&'static str, u8> = BTreeMap::new();
    let mut stack: Vec<&'static str> = Vec::new();

    fn dfs<'a>(
        current: &'static str,
        nodes: &'a std::collections::BTreeMap<&'static str, &'a DependencyNode>,
        color: &mut BTreeMap<&'static str, u8>,
        stack: &mut Vec<&'static str>,
    ) -> Option<Vec<&'static str>> {
        color.insert(current, 1);
        stack.push(current);
        if let Some(node) = nodes.get(current).copied() {
            // The traversal follows declared dependency edges.
            for dep in node.dependencies {
                let target = dep.identity().name();
                if !nodes.contains_key(target) {
                    continue;
                }
                match color.get(target).copied().unwrap_or(0) {
                    0 => {
                        if let Some(cycle) = dfs(target, nodes, color, stack) {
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
            // The traversal follows declared alias (binding) edges.
            if let Some(target) = node.binding_target
                && nodes.contains_key(target)
            {
                match color.get(target).copied().unwrap_or(0) {
                    0 => {
                        if let Some(cycle) = dfs(target, nodes, color, stack) {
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

    for key in nodes.keys().copied() {
        if color.get(key).copied().unwrap_or(0) == 0
            && let Some(cycle) = dfs(key, nodes, &mut color, &mut stack)
        {
            return Some(cycle);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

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
    fn declared_cycle_through_binding_edges_is_reported() {
        let a = node("a", &[], Some("b"));
        let b = node("b", &[], Some("a"));
        let nodes = BTreeMap::from([("a", &a), ("b", &b)]);
        assert_eq!(declared_cycle_path(&nodes), Some(vec!["a", "b", "a"]));
    }

    #[test]
    fn declared_cycle_through_dependency_edges_is_reported() {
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
        let a = node("a", A_DEPS, None);
        let b = node("b", B_DEPS, None);
        let nodes = BTreeMap::from([("a", &a), ("b", &b)]);
        assert_eq!(declared_cycle_path(&nodes), Some(vec!["a", "b", "a"]));
    }
}
