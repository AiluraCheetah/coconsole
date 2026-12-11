//! Synchronous cached singleton resolution: one owner builds, waiters park.

use std::sync::Arc;

use crate::graph;
use crate::registry::ResolveError;
use crate::wait_edges::{AttemptScope, Coordinator, WaitError, current_attempt};

use super::{SingletonLeaseHandoff, SingletonSlot, SingletonWaiter};

/// Shared singleton coordination for typed and erased resolution.
///
/// One thread becomes the constructing owner without holding the state lock
/// during the constructor; waiters observe either the successful instance or
/// a later retry. Failures and panics are never cached as instances.
///
/// Ownership is a lease ([`SingletonLease`]): the guard releases only that
/// attempt's building state when the attempt returns, reports cooperative
/// cancellation as its error, or unwinds through a panic, and a stale lease
/// can never clear a newer attempt's lease or a published value. Waiters
/// register ([`SingletonWaiter`]) so a cancelled waiter deregisters only
/// itself without stealing the active lease.
///
/// Each resolution chain is one wait-graph attempt ([`AttemptScope`]). Before
/// parking, a waiter registers one edge to the current owner; walking the
/// wait-for graph detects a cross-task cycle and returns
/// [`DependencyGraphError::Cycle`] instead of deadlocking. The wait graph
/// mutex is only held for edge bookkeeping, never while a constructor runs.
/// Waits that cross frozen registries cannot share an edge and are not
/// covered by that detection.
pub(crate) fn resolve_singleton_cached<T, E>(
    coordinator: &Coordinator,
    name: &'static str,
    cache: &SingletonSlot,
    build: impl FnOnce() -> Result<T, ResolveError<E>>,
) -> Result<Arc<T>, ResolveError<E>>
where
    T: 'static + Send + Sync,
{
    let _attempt = AttemptScope::enter(coordinator);
    let mut build = Some(build);
    // Declared before the per-iteration state guard so that, on return, the
    // guard is dropped (unlocking) before this waiter guard re-locks to
    // deregister; explicit `drop(guard)` below keeps the same order obvious.
    let mut waiter: Option<SingletonWaiter<'_>> = None;
    loop {
        let mut guard = cache.lock_state();
        if let Some(existing) = guard.value.as_ref() {
            let arc = existing
                .downcast_ref::<Arc<T>>()
                .expect("singleton cache type matches descriptor");
            let arc = Arc::clone(arc);
            drop(guard);
            return Ok(arc);
        }
        // A cancelled waiter never becomes the owner, even if the attempt it
        // was waiting on has since failed and the slot is idle again. (A
        // value published before the cancellation landed is served above.)
        if let Some(registered) = &waiter
            && guard.cancelled_waiter_tokens.contains(&registered.token)
        {
            drop(guard);
            return Err(ResolveError::Cancelled { name });
        }
        if guard.building {
            // Avoid self-deadlock on a reentrant same-thread cycle.
            if guard.owner == Some(std::thread::current().id()) {
                let error = ResolveError::Graph {
                    error: graph::DependencyGraphError::Cycle { path: vec![name] },
                };
                drop(guard);
                return Err(error);
            }
            if waiter.is_none() {
                guard.next_waiter_token += 1;
                let token = guard.next_waiter_token;
                guard.waiters.insert(token, None);
                waiter = Some(SingletonWaiter { slot: cache, token });
            }
            // Register the wait edge while the slot lock is still held: the
            // owner needs that same lock to publish or release, so it cannot
            // finish between this edge insertion and parking. A cycle closes
            // here instead of leaving both attempts blocked forever.
            let edge = match (current_attempt(), guard.owner_attempt.clone()) {
                (Some(from), Some(owner)) => {
                    match coordinator.wait_for(&from, &owner, name, cache.lease_key(&guard)) {
                        Ok(edge) => Some(edge),
                        Err(WaitError::Cycle { path }) => {
                            drop(guard);
                            drop(waiter.take());
                            return Err(ResolveError::Graph {
                                error: graph::DependencyGraphError::Cycle { path },
                            });
                        }
                        Err(WaitError::Foreign) => None,
                    }
                }
                _ => None,
            };
            guard = cache
                .condvar
                .wait(guard)
                .unwrap_or_else(|poison| poison.into_inner());
            drop(edge);
            continue;
        }

        // Become the constructing owner without holding the state lock during
        // the user constructor. The lease guard releases this attempt on
        // every exit path, including panic unwinding. Racing callers that
        // lose the lease simply loop back and wait.
        drop(guard);
        // Waiter-to-owner handoff (04.20): for a registered waiter, observing
        // cancellation, ending the registration, and granting the lease
        // happen in one lock hold inside `try_begin_lease_for_waiter`, so a
        // cancellation landing after the loop-top check above is either
        // observed there — before ownership, so this attempt returns
        // `Cancelled` and never constructs — or is a no-op after ownership.
        // It can no longer be erased by waiter cleanup between a separate
        // post-lease check and the registration drop. A caller that never
        // waited takes the plain lease path.
        let mut lease = match waiter.as_ref() {
            Some(registered) => match cache.try_begin_lease_for_waiter(registered.token) {
                SingletonLeaseHandoff::Acquired(lease) => lease,
                SingletonLeaseHandoff::Cancelled => {
                    return Err(ResolveError::Cancelled { name });
                }
                SingletonLeaseHandoff::Busy => continue,
            },
            None => {
                let Some(lease) = cache.try_begin_lease() else {
                    continue;
                };
                lease
            }
        };
        // The registration already ended at the handoff (or there never was
        // one); dropping the guard now only removes an absent token, so it
        // can never erase a cancellation recorded after the transition.
        drop(waiter.take());
        // On failure or cooperative cancellation the `?` returns through the
        // lease guard, which releases only this attempt and wakes the
        // waiters for a retry; a panic unwinds through it the same way.
        let value = build.take().expect("singleton constructor runs once")()?;
        let arc = Arc::new(value);
        let mut guard = cache.lock_state();
        // Invariant: the slot still carries this lease's token — only this
        // lease can clear it, and it is cleared below — so no newer attempt
        // can have published concurrently.
        debug_assert!(guard.building && guard.owner_token == lease.token);
        let wakers = cache.publish(
            &mut guard,
            Box::new(Arc::clone(&arc)) as Box<dyn core::any::Any + Send + Sync>,
        );
        lease.disarm();
        cache.condvar.notify_all();
        drop(guard);
        for waker in wakers {
            waker.wake();
        }
        return Ok(arc);
    }
}
