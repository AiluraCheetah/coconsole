//! Shared bounded-wait helpers for in-repo tests.
//!
//! This crate is a dev-only leaf (ADR-22 amendment, #307): it depends on no
//! other workspace crate and exists only so workspace test targets share one
//! bounded polling implementation. It is not part of any consumer's normal
//! dependency graph and is never published.

use std::{
    future::Future,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

/// Poll `future` until it completes, bounded by a 10 second deadline.
///
/// A future that stays pending past the deadline panics with
/// "future did not complete within the block_on deadline" instead of
/// spinning the test thread forever. The 1ms sleep between polls only
/// guards a stalled future; futures exercised here are ready promptly.
pub fn complete<F: Future>(future: F) -> F::Output {
    let mut future = Box::pin(future);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(output) => return output,
            Poll::Pending => {
                assert!(
                    Instant::now() < deadline,
                    "future did not complete within the block_on deadline"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

/// Poll `future` exactly once, panicking with `message` if it is pending.
///
/// For immediacy assertions: sites that require a future to be ready on
/// the first poll keep that semantics instead of loosening to [`complete`].
pub fn complete_immediately<F: Future>(future: F, message: &str) -> F::Output {
    let mut future = Box::pin(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("{message}"),
    }
}
