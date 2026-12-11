//! Cooperative cancellation token for one invocation (see `super::ExecutionContext`).

use core::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

/// Cooperative cancellation request and observation for one invocation.
///
/// Clones share one state: cancelling through any clone is observable
/// through every clone, and [`cancelled`](Self::cancelled) futures wake
/// then. Cancellation never forcibly interrupts blocking work, and
/// panics are not converted into cancellation outcomes.
#[derive(Clone)]
pub struct CancellationToken {
    /// Shared cancellation state; clones observe the same state.
    inner: Arc<CancellationInner>,
}

/// Shared inner state behind every clone of a [`CancellationToken`].
struct CancellationInner {
    /// Mutex-guarded cancellation state shared by all token clones and
    /// their waiter registrations.
    state: Mutex<CancellationState>,
    /// Monotonic counter handing out unique per-future registration ids.
    next_registration: AtomicU64,
}

/// Mutex-guarded cancellation flag and pending waiter registrations.
struct CancellationState {
    /// Whether cancellation has been requested; once true it stays true.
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
    /// The token whose cancellation this future waits for.
    token: &'a CancellationToken,
    /// Registration id used to deregister on drop.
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

#[cfg(test)]
mod tests {
    use super::CancellationToken;

    struct CountingWaker {
        wakes: std::sync::atomic::AtomicUsize,
        woken: std::sync::atomic::AtomicBool,
    }

    impl CountingWaker {
        fn new() -> std::sync::Arc<Self> {
            std::sync::Arc::new(Self {
                wakes: std::sync::atomic::AtomicUsize::new(0),
                woken: std::sync::atomic::AtomicBool::new(false),
            })
        }
    }

    impl std::task::Wake for CountingWaker {
        fn wake(self: std::sync::Arc<Self>) {
            self.wakes.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.woken.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[test]
    fn token_clone_cancel_is_observed_by_every_clone() {
        let token = CancellationToken::new();
        let clone = token.clone();
        assert!(!token.is_cancelled());
        assert!(!clone.is_cancelled());

        clone.cancel();
        clone.cancel();

        assert!(token.is_cancelled());
        assert!(clone.is_cancelled());
    }

    #[test]
    fn cancelled_future_is_ready_once_cancelled_and_wakes_waiters() {
        use std::future::Future;
        use std::sync::atomic::Ordering;
        use std::task::{Context, Poll};

        let token = CancellationToken::new();
        let waker_state = CountingWaker::new();
        let waker = std::task::Waker::from(waker_state.clone());
        let mut waiter_context = Context::from_waker(&waker);
        let mut cancelled = Box::pin(token.cancelled());

        assert!(matches!(
            cancelled.as_mut().poll(&mut waiter_context),
            Poll::Pending
        ));
        assert_eq!(waker_state.wakes.load(Ordering::SeqCst), 0);

        token.cancel();

        assert_eq!(waker_state.wakes.load(Ordering::SeqCst), 1);
        assert!(matches!(
            cancelled.as_mut().poll(&mut waiter_context),
            Poll::Ready(())
        ));
    }

    #[test]
    fn dropped_waiter_future_deregisters_its_waker() {
        use std::future::Future;
        use std::sync::atomic::Ordering;
        use std::task::{Context, Poll};

        let token = CancellationToken::new();
        let dropped_state = CountingWaker::new();
        let live_state = CountingWaker::new();

        {
            let mut dropped = Box::pin(token.cancelled());
            let dropped_waker = std::task::Waker::from(dropped_state.clone());
            assert!(matches!(
                dropped
                    .as_mut()
                    .poll(&mut Context::from_waker(&dropped_waker)),
                Poll::Pending
            ));
        }

        let mut live = Box::pin(token.cancelled());
        let live_waker = std::task::Waker::from(live_state.clone());
        assert!(matches!(
            live.as_mut().poll(&mut Context::from_waker(&live_waker)),
            Poll::Pending
        ));

        token.cancel();

        assert_eq!(dropped_state.wakes.load(Ordering::SeqCst), 0);
        assert_eq!(live_state.wakes.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn dropping_one_waiter_keeps_a_sibling_sharing_the_waker_registered() {
        use std::future::Future;
        use std::task::{Context, Poll};

        let token = CancellationToken::new();
        let shared_state = CountingWaker::new();
        let shared_waker = std::task::Waker::from(shared_state.clone());

        let mut first = Box::pin(token.cancelled());
        let mut second = Box::pin(token.cancelled());
        let mut context = Context::from_waker(&shared_waker);
        assert!(matches!(first.as_mut().poll(&mut context), Poll::Pending));
        assert!(matches!(second.as_mut().poll(&mut context), Poll::Pending));

        drop(first);
        token.cancel();

        // The surviving sibling was still registered under its own id, so
        // cancellation woke the shared task waker instead of nobody.
        assert!(shared_state.wakes.load(std::sync::atomic::Ordering::SeqCst) >= 1);
        assert!(matches!(
            second.as_mut().poll(&mut context),
            Poll::Ready(())
        ));
    }

    #[test]
    fn cancel_racing_waker_registration_never_loses_the_wakeup() {
        use std::future::Future;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::task::{Context, Poll, Waker};
        use std::time::{Duration, Instant};

        let deadline = Instant::now() + Duration::from_secs(30);
        for iteration in 0..512 {
            let token = CancellationToken::new();
            let start = Arc::new(AtomicBool::new(false));
            let cancelling = {
                let token = token.clone();
                let start = start.clone();
                std::thread::spawn(move || {
                    while !start.load(Ordering::SeqCst) {
                        std::hint::spin_loop();
                    }
                    token.cancel();
                })
            };
            let state = CountingWaker::new();
            let waker = Waker::from(state.clone());
            let mut waiter_context = Context::from_waker(&waker);
            let mut future = Box::pin(token.cancelled());
            start.store(true, Ordering::SeqCst);

            let mut registered = false;
            loop {
                match future.as_mut().poll(&mut waiter_context) {
                    Poll::Ready(()) => break,
                    Poll::Pending => {
                        registered = true;
                        while !state.woken.swap(false, Ordering::SeqCst) {
                            assert!(
                                Instant::now() < deadline,
                                "lost wakeup at iteration {iteration}"
                            );
                            std::hint::spin_loop();
                        }
                    }
                }
            }
            cancelling.join().unwrap();
            if registered {
                assert!(
                    state.wakes.load(Ordering::SeqCst) >= 1,
                    "iteration {iteration}: registered waker was never woken"
                );
            }
        }
    }

    #[test]
    fn cancel_wakes_every_registered_waiter_exactly_once() {
        use std::future::Future;
        use std::sync::atomic::Ordering;
        use std::task::{Context, Poll, Waker};

        let token = CancellationToken::new();
        let states: Vec<_> = (0..3).map(|_| CountingWaker::new()).collect();
        let wakers: Vec<Waker> = states
            .iter()
            .map(|state| Waker::from(state.clone()))
            .collect();
        let mut futures: Vec<_> = (0..3).map(|_| Box::pin(token.cancelled())).collect();

        for (future, waker) in futures.iter_mut().zip(&wakers) {
            let mut context = Context::from_waker(waker);
            assert!(matches!(future.as_mut().poll(&mut context), Poll::Pending));
        }
        token.cancel();
        for (index, (future, waker)) in futures.iter_mut().zip(&wakers).enumerate() {
            assert_eq!(
                states[index].wakes.load(Ordering::SeqCst),
                1,
                "waiter {index}"
            );
            let mut context = Context::from_waker(waker);
            assert!(matches!(
                future.as_mut().poll(&mut context),
                Poll::Ready(())
            ));
        }
    }

    #[test]
    fn cancel_after_waiter_drop_completes_without_deadlock() {
        use std::future::Future;
        use std::task::{Context, Poll, Waker};

        let token = CancellationToken::new();
        {
            let waker = Waker::from(CountingWaker::new());
            let mut context = Context::from_waker(&waker);
            let mut future = Box::pin(token.cancelled());
            assert!(matches!(future.as_mut().poll(&mut context), Poll::Pending));
        }
        token.cancel();
        assert!(token.is_cancelled());
    }
}
