//! Static projection of frozen service descriptors.

use std::any::TypeId;

use crate::{ConstructorMode, DependencyRequest, EntryKind, ServiceLifetime};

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
    /// Projected nodes in declaration order.
    nodes: Vec<DependencyNode>,
}

impl DependencyGraph {
    /// Projected nodes in declaration order.
    pub fn nodes(&self) -> &[DependencyNode] {
        &self.nodes
    }

    /// Number of projected nodes.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether the graph has no nodes.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Iterator over projected nodes in declaration order.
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

mod validation;
