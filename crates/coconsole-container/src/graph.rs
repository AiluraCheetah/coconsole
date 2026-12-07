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
    /// Project the frozen declared dependency graph without constructing services.
    pub fn dependency_graph(&self) -> DependencyGraph {
        let mut nodes = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            let metadata = entry.payload.metadata();
            let kind = match entry.payload {
                EntryPayload::Service { .. } => EntryKind::Service,
                EntryPayload::Binding { .. } => EntryKind::Binding,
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
