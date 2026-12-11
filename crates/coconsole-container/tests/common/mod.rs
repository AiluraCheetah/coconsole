//! Helpers shared by this crate's integration tests.
//!
//! Generic bounded waits, the rendezvous gate and the root/outer error
//! fixtures live in `coconsole-test-support`; only container-shaped
//! helpers stay here. Each integration test file is its own crate, so
//! shared helpers are pulled in with `mod common;`.

#[allow(dead_code, unused_imports)]
pub use coconsole_test_support::{Gate, OuterError, RootError, run_bounded};

use coconsole_container::{DependencyOwnership, DependencyRequest, ServiceIdentityRef};

/// Shorthand for a required, owned typed dependency request.
#[allow(dead_code)]
pub const fn required_dep(
    identity: ServiceIdentityRef,
    type_id: std::any::TypeId,
) -> DependencyRequest {
    DependencyRequest::required_typed(identity, type_id, DependencyOwnership::Owned)
}

/// Shorthand for a required, shared typed dependency request.
#[allow(dead_code)]
pub const fn shared_dep(
    identity: ServiceIdentityRef,
    type_id: std::any::TypeId,
) -> DependencyRequest {
    DependencyRequest::required_typed(identity, type_id, DependencyOwnership::Shared)
}
