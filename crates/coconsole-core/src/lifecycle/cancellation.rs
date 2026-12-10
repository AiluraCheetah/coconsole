//! Cooperative cancellation token for one invocation (see `super::ExecutionContext`).

use core::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

/// Cooperative cancellation request and observation for one invocation.
///
/// Clones share a single cancellation state: requesting cancellation through
/// any clone makes it observable through every clone, and
/// [`cancelled`](Self::cancelled) futures wake at that point. Cancellation
/// is cooperative only — it never forcibly interrupts blocking work, and
/// resource release stays with normal Rust RAII as the observing work
/// unwinds or returns (SPEC-14). Panics are unaffected: they retain natural
/// Rust behavior and are not converted into cancellation outcomes.
#[derive(Clone)]
pub struct CancellationToken {
    inner: Arc<CancellationInner>,
}

struct CancellationInner {
    state: Mutex<CancellationState>,
    next_registration: AtomicU64,
}

struct CancellationState {
    cancelled: bool,
    // Registrations are keyed by a unique per-future id, never by waker
    // identity: futures of one task share an equivalent waker, so removing
    // by `will_wake` would deregister a still-pending sibling.
    wakers: Vec<(u64, Waker)>,
}

impl CancellationInner {
    /// Locks the shared state, recovering from poisoning instead of wedging
    /// cancellation: a poisoned lock only means a previous holder panicked,
    /// and the guarded flag/waker state remains readable either way.
    fn lock_state(&self) -> MutexGuard<'_, CancellationState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl CancellationToken {
    /// Creates a token that starts uncancelled.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(CancellationInner {
                state: Mutex::new(CancellationState {
                    cancelled: false,
                    wakers: Vec::new(),
                }),
                next_registration: AtomicU64::new(1),
            }),
        }
    }

    /// Requests cancellation. Idempotent: later requests have no effect.
    pub fn cancel(&self) {
        let wakers = {
            let mut state = self.inner.lock_state();
            if state.cancelled {
                Vec::new()
            } else {
                state.cancelled = true;
                std::mem::take(&mut state.wakers)
            }
        };
        for (_registration, waker) in wakers {
            waker.wake();
        }
    }

    /// Whether cancellation has been requested through any clone.
    pub fn is_cancelled(&self) -> bool {
        self.inner.lock_state().cancelled
    }

    /// Resolves once cancellation has been requested through any clone.
    ///
    /// If the token is already cancelled, the future is immediately ready.
    /// Dropping the future before cancellation deregisters its waker, so
    /// abandoned waiters do not accumulate in the token state.
    pub fn cancelled(&self) -> Cancelled<'_> {
        Cancelled {
            token: self,
            registration: self.inner.next_registration.fetch_add(1, Ordering::SeqCst),
        }
    }
}

/// Future returned by [`CancellationToken::cancelled`].
///
/// Registers the polling waker under this future's own registration id on
/// each pending poll (replacing only its previous entry) and removes that
/// id on drop, so a dropped waiter neither wakes later nor deregisters a
/// sibling that happens to share the same task waker.
pub struct Cancelled<'a> {
    token: &'a CancellationToken,
    registration: u64,
}

impl Future for Cancelled<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        let this = self.get_mut();
        let mut state = this.token.inner.lock_state();
        if state.cancelled {
            return Poll::Ready(());
        }
        // Re-checking under the same lock that `cancel` sets the flag
        // under closes the register-or-miss race: a cancellation either
        // lands before this registration (observed above) or drains
        // this waker after it.
        state.wakers.retain(|entry| entry.0 != this.registration);
        state
            .wakers
            .push((this.registration, context.waker().clone()));
        Poll::Pending
    }
}

impl Drop for Cancelled<'_> {
    fn drop(&mut self) {
        self.token
            .inner
            .lock_state()
            .wakers
            .retain(|entry| entry.0 != self.registration);
    }
}

impl Default for CancellationToken {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for CancellationToken {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
}

impl Eq for CancellationToken {}

impl fmt::Debug for CancellationToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CancellationToken")
            .field("cancelled", &self.is_cancelled())
            .finish()
    }
}
