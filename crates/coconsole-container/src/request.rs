//! Dependency requests: ownership, presence kind, and the typed
//! request value carried by service descriptors.

use std::any::TypeId;

use crate::{DependencyKind, ServiceIdentityRef};

/// Ownership mode requested for a declared dependency.
///
/// `Owned` consumes the dependency as `T`; `Shared` consumes it as `Arc<T>`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum DependencyOwnership {
    /// The dependency is consumed as an owned value.
    Owned,
    /// The dependency is consumed as a shared `Arc<T>`.
    Shared,
    /// Ownership is not recorded.
    Unknown,
}
/// Type identity used when a request does not record one.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct UnknownDependency;

/// One ordered dependency request declared by a service constructor.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct DependencyRequest {
    /// Declared dependency identity.
    identity: ServiceIdentityRef,
    /// Required or optional.
    kind: DependencyKind,
    /// Expected service type identity ([`UnknownDependency`] when unrecorded).
    type_id: TypeId,
    /// Owned value or shared `Arc` cache expectation.
    ownership: DependencyOwnership,
}

impl DependencyRequest {
    /// Declares a required dependency with unrecorded type/ownership; prefer [`Self::required_typed`].
    pub const fn required(identity: ServiceIdentityRef) -> Self {
        Self::new(
            identity,
            DependencyKind::Required,
            TypeId::of::<UnknownDependency>(),
            DependencyOwnership::Unknown,
        )
    }

    /// Declares an optional dependency with unrecorded type/ownership; prefer [`Self::optional_typed`].
    pub const fn optional(identity: ServiceIdentityRef) -> Self {
        Self::new(
            identity,
            DependencyKind::Optional,
            TypeId::of::<UnknownDependency>(),
            DependencyOwnership::Unknown,
        )
    }

    /// Declares a required typed dependency.
    pub const fn required_typed(
        identity: ServiceIdentityRef,
        type_id: TypeId,
        ownership: DependencyOwnership,
    ) -> Self {
        Self::new(identity, DependencyKind::Required, type_id, ownership)
    }

    /// Declares an optional typed dependency.
    pub const fn optional_typed(
        identity: ServiceIdentityRef,
        type_id: TypeId,
        ownership: DependencyOwnership,
    ) -> Self {
        Self::new(identity, DependencyKind::Optional, type_id, ownership)
    }

    const fn new(
        identity: ServiceIdentityRef,
        kind: DependencyKind,
        type_id: TypeId,
        ownership: DependencyOwnership,
    ) -> Self {
        Self {
            identity,
            kind,
            type_id,
            ownership,
        }
    }

    /// The requested service identity.
    pub const fn identity(&self) -> ServiceIdentityRef {
        self.identity
    }

    /// Whether the dependency is required or optional.
    pub const fn kind(&self) -> DependencyKind {
        self.kind
    }

    /// Expected type identity of the requested dependency.
    pub const fn type_id(&self) -> TypeId {
        self.type_id
    }

    /// Requested ownership mode of the dependency.
    pub const fn ownership(&self) -> DependencyOwnership {
        self.ownership
    }
}
