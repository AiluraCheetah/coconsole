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
    /// Ownership is not recorded by the legacy request.
    Unknown,
}
/// Type identity used when a legacy dependency request does not record one.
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
    /// Declares a required dependency.
    ///
    /// This compatibility constructor records only the service identity. Generated
    /// metadata should use [`Self::required_typed`] so type identity and
    /// ownership remain explicit.
    pub const fn required(identity: ServiceIdentityRef) -> Self {
        Self {
            identity,
            kind: DependencyKind::Required,
            type_id: TypeId::of::<UnknownDependency>(),
            ownership: DependencyOwnership::Unknown,
        }
    }

    /// Declares an optional dependency.
    ///
    /// This compatibility constructor records only the service identity. Generated
    /// metadata should use [`Self::optional_typed`] so type identity and
    /// ownership remain explicit.
    pub const fn optional(identity: ServiceIdentityRef) -> Self {
        Self {
            identity,
            kind: DependencyKind::Optional,
            type_id: TypeId::of::<UnknownDependency>(),
            ownership: DependencyOwnership::Unknown,
        }
    }

    /// Narrow typed construction path for generated dependency metadata.
    pub const fn required_typed(
        identity: ServiceIdentityRef,
        type_id: TypeId,
        ownership: DependencyOwnership,
    ) -> Self {
        Self {
            identity,
            kind: DependencyKind::Required,
            type_id,
            ownership,
        }
    }

    /// Narrow typed construction path for generated dependency metadata.
    pub const fn optional_typed(
        identity: ServiceIdentityRef,
        type_id: TypeId,
        ownership: DependencyOwnership,
    ) -> Self {
        Self {
            identity,
            kind: DependencyKind::Optional,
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
