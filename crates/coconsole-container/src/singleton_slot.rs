//! Singleton slot state, owner lease, waiter registration, and the shared
//! coordination used by typed and erased singleton resolution (04.14-04.16).

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::graph;
use crate::registry::ResolveError;
use crate::wait_edges::{AttemptScope, Coordinator, WaitError, current_attempt};

pub(crate) struct SingletonState {
    pub(crate) value: Option<Box<dyn core::any::Any + Send + Sync>>,
    pub(crate) building: bool,
    pub(crate) owner: Option<std::thread::ThreadId>,
    /// Resolution attempt holding the lease; wait edges target it.
    pub(crate) owner_attempt: Option<crate::wait_edges::AttemptIdentity>,
    /// Token of the attempt currently holding the building lease; 0 = none.
    pub(crate) owner_token: u64,
    pub(crate) next_owner_token: u64,
    /// Tokens of callers registered as waiting on the in-progress attempt.
    pub(crate) waiter_tokens: HashSet<u64>,
    /// Registered waiter tokens cancelled before the attempt published.
    pub(crate) cancelled_waiter_tokens: HashSet<u64>,
    pub(crate) next_waiter_token: u64,
}

pub(crate) struct SingletonSlot {
    pub(crate) state: Mutex<SingletonState>,
    pub(crate) condvar: std::sync::Condvar,
}

/// Outcome of the atomic waiter-to-owner handoff (04.20, issue #181).
pub(crate) enum SingletonLeaseHandoff<'a> {
    /// The caller is now the constructing owner; its waiter registration
    /// ended in the same lock hold that granted the lease.
    Acquired(SingletonLease<'a>),
    /// Cancellation was recorded before the handoff: no lease was granted,
    /// so the caller returns its cancellation error without constructing.
    Cancelled,
    /// Another attempt owns (or has published into) the slot; the caller
    /// keeps its waiter registration and retries the resolution loop.
    Busy,
}

impl SingletonSlot {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(SingletonState {
                value: None,
                building: false,
                owner: None,
                owner_attempt: None,
                owner_token: 0,
                next_owner_token: 0,
                waiter_tokens: HashSet::new(),
                cancelled_waiter_tokens: HashSet::new(),
                next_waiter_token: 0,
            }),
            condvar: std::sync::Condvar::new(),
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, SingletonState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// Marks the slot building under a fresh owner token. The caller must
    /// hold the state lock and have already observed the slot idle.
    fn grant_building_lease(state: &mut SingletonState) -> u64 {
        state.next_owner_token += 1;
        let token = state.next_owner_token;
        state.building = true;
        state.owner = Some(std::thread::current().id());
        state.owner_attempt = current_attempt();
        state.owner_token = token;
        token
    }

    /// Takes the building lease for a new attempt on this slot, atomically
    /// with observing the slot idle: returns `None` when the slot already
    /// has an owner or a published value, so two racing callers can never
    /// both become owners.
    pub(crate) fn try_begin_lease(&self) -> Option<SingletonLease<'_>> {
        let mut guard = self.lock_state();
        if guard.building || guard.value.is_some() {
            return None;
        }
        let token = Self::grant_building_lease(&mut guard);
        Some(SingletonLease {
            slot: self,
            token,
            armed: true,
        })
    }

    /// Atomically hands the building lease to a registered waiter.
    ///
    /// Linearization point (04.20): the single state-lock hold below
    /// observes the waiter's cancellation marker, ends its waiter
    /// registration, and grants the owner lease, with no lock release in
    /// between, so `cancel_waiter` — which takes the same lock — cannot
    /// interleave. The invariants on each side of that point are:
    ///
    /// - Cancellation recorded before the hold: the marker is observed and
    ///   [`SingletonLeaseHandoff::Cancelled`] is returned. No lease is
    ///   granted, so the caller returns its cancellation error without
    ///   constructing; the slot stays idle for a surviving caller to retry.
    /// - Cancellation arriving after the hold: the registration was already
    ///   removed in the same hold, so `cancel_waiter` finds no registered
    ///   token and is a no-op. The caller is the owner from here on; owner
    ///   cancellation remains cooperative (the constructor's own error) or
    ///   unwinding through the lease, never a waiter-token effect.
    ///
    /// A busy or published slot decides nothing
    /// ([`SingletonLeaseHandoff::Busy`]): the waiter stays registered. The
    /// granted lease carries a fresh owner token, so the existing
    /// owner-token protection still stops a stale lease from clearing this
    /// attempt's state.
    pub(crate) fn try_begin_lease_for_waiter(
        &self,
        waiter_token: u64,
    ) -> SingletonLeaseHandoff<'_> {
        let mut guard = self.lock_state();
        if guard.building || guard.value.is_some() {
            return SingletonLeaseHandoff::Busy;
        }
        if guard.cancelled_waiter_tokens.contains(&waiter_token) {
            guard.waiter_tokens.remove(&waiter_token);
            guard.cancelled_waiter_tokens.remove(&waiter_token);
            return SingletonLeaseHandoff::Cancelled;
        }
        guard.waiter_tokens.remove(&waiter_token);
        let token = Self::grant_building_lease(&mut guard);
        SingletonLeaseHandoff::Acquired(SingletonLease {
            slot: self,
            token,
            armed: true,
        })
    }

    /// Cancels one registered waiter: it returns without touching the active
    /// owner's lease, and surviving waiters keep waiting. Cancelling a token
    /// that is no longer registered (already served or deregistered) is a
    /// no-op. Staged for the async execution boundary (05.15); the
    /// synchronous API exposes no cancellation trigger yet.
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "Staged for the async execution boundary (05.15)")
    )]
    pub(crate) fn cancel_waiter(&self, token: u64) {
        let mut guard = self.lock_state();
        if guard.waiter_tokens.contains(&token) {
            guard.cancelled_waiter_tokens.insert(token);
            self.condvar.notify_all();
        }
    }
}

/// Ownership-aware building lease for one singleton attempt (04.16).
///
/// Dropping an armed lease — on failure, cooperative cancellation, panic
/// unwinding, or any other exit from the owning attempt — releases the slot
/// and wakes its waiters, but only while the slot still carries this lease's
/// token: a stale lease dropped after a newer attempt took over, or after a
/// value was published, changes nothing.
pub(crate) struct SingletonLease<'a> {
    pub(crate) slot: &'a SingletonSlot,
    pub(crate) token: u64,
    pub(crate) armed: bool,
}

impl SingletonLease<'_> {
    pub(crate) fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for SingletonLease<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut guard = self.slot.lock_state();
        if guard.building && guard.owner_token == self.token {
            guard.building = false;
            guard.owner = None;
            guard.owner_attempt = None;
            guard.owner_token = 0;
            self.slot.condvar.notify_all();
        }
    }
}

/// Registration of one caller waiting on an in-progress attempt.
///
/// Dropping the registration (on publication, cancellation, or unwinding)
/// removes only this waiter's token; it never touches the owner's lease.
pub(crate) struct SingletonWaiter<'a> {
    pub(crate) slot: &'a SingletonSlot,
    pub(crate) token: u64,
}

impl Drop for SingletonWaiter<'_> {
    fn drop(&mut self) {
        let mut guard = self.slot.lock_state();
        guard.waiter_tokens.remove(&self.token);
        guard.cancelled_waiter_tokens.remove(&self.token);
    }
}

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
                guard.waiter_tokens.insert(token);
                waiter = Some(SingletonWaiter { slot: cache, token });
            }
            // Register the wait edge while the slot lock is still held: the
            // owner needs that same lock to publish or release, so it cannot
            // finish between this edge insertion and parking. A cycle closes
            // here instead of leaving both attempts blocked forever.
            let edge = match (current_attempt(), guard.owner_attempt.clone()) {
                (Some(from), Some(owner)) => match coordinator.wait_for(&from, &owner, name) {
                    Ok(edge) => Some(edge),
                    Err(WaitError::Cycle { path }) => {
                        drop(guard);
                        drop(waiter.take());
                        return Err(ResolveError::Graph {
                            error: graph::DependencyGraphError::Cycle { path },
                        });
                    }
                    Err(WaitError::Foreign) => None,
                },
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
        guard.value = Some(Box::new(Arc::clone(&arc)) as Box<dyn core::any::Any + Send + Sync>);
        guard.building = false;
        guard.owner = None;
        guard.owner_attempt = None;
        guard.owner_token = 0;
        lease.disarm();
        cache.condvar.notify_all();
        drop(guard);
        return Ok(arc);
    }
}
