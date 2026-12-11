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

use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, MutexGuard};

use coconsole_container::{FrozenServices, TypedInvokeError};

/// Serializes tests that share process-wide counters/statics in this
/// binary. Poison-tolerant: a panicking holder does not wedge later cases.
#[allow(dead_code)]
pub fn lock_tests() -> MutexGuard<'static, ()> {
    static TEST_LOCK: Mutex<()> = Mutex::new(());
    TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

/// Reader trait fixture shared by the graph/optional trait-binding cases.
#[allow(dead_code)]
pub trait Reader: Send + Sync {
    fn value(&self) -> u32;
}

/// `Reader` implementation fixture.
#[allow(dead_code)]
pub struct Impl(pub u32);

impl Reader for Impl {
    fn value(&self) -> u32 {
        self.0
    }
}

/// Builds the shared `Impl(7)` fixture.
#[allow(dead_code)]
pub fn build_impl() -> Impl {
    Impl(7)
}

/// Async erased invoker fixture returning `Impl(9)`.
#[allow(dead_code)]
pub fn invoke_impl_async<'a>(
    _services: &'a FrozenServices,
) -> Pin<
    Box<dyn Future<Output = Result<Impl, TypedInvokeError<std::convert::Infallible>>> + Send + 'a>,
> {
    Box::pin(async move { Ok(Impl(9)) })
}
