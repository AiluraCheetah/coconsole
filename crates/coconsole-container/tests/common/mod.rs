//! Helpers shared by this crate's integration tests.
//!
//! Each integration test file is its own crate, so shared helpers live
//! here and are pulled in with `mod common;`.

pub mod gate;

use std::error::Error;

use coconsole_container::{DependencyOwnership, DependencyRequest, ServiceIdentityRef};
use std::time::Duration;

/// Upper bound for one concurrent scenario.
///
/// The rendezvous completes in microseconds, so the bound never fires on a
/// healthy run; it only turns a hypothetical deadlock into an explicit test
/// failure. On expiry the scenario thread is detached: it owns everything it
/// touches, so the panic is sound and the process can still exit.
#[allow(dead_code)]
pub const SCENARIO_BOUND: Duration = Duration::from_secs(10);

#[allow(dead_code)]
pub fn run_bounded<R: Send + 'static>(scenario: impl FnOnce() -> R + Send + 'static) -> R {
    let (sender, receiver) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        let _ = sender.send(scenario());
    });
    match receiver.recv_timeout(SCENARIO_BOUND) {
        Ok(value) => {
            handle.join().expect("scenario thread finished");
            value
        }
        Err(_) => panic!(
            "concurrent scenario did not finish within {SCENARIO_BOUND:?}: \
             an owner or waiter is stuck (possible deadlock)"
        ),
    }
}

#[derive(Debug)]
#[allow(dead_code)]
pub struct RootCause;

impl core::fmt::Display for RootCause {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("root cause")
    }
}

impl Error for RootCause {}

#[derive(Debug)]
#[allow(dead_code)]
pub struct OuterError(pub RootCause);

impl core::fmt::Display for OuterError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("outer failure")
    }
}

impl Error for OuterError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.0)
    }
}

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
