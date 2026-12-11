//! Singleton slot state, owner lease, waiter registration, and the shared
//! coordination used by typed and erased singleton resolution.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Poll, Waker};

use crate::graph;
use crate::registry::ResolveError;
use crate::wait_edges::{
    AttemptScope, Coordinator, InstalledAttempt, LeaseKey, WaitEdge, WaitError, current_attempt,
    enter_constructor, in_constructor,
};

pub(crate) struct SingletonState {
    pub(crate) value: Option<Box<dyn core::any::Any + Send + Sync>>,
    pub(crate) building: bool,
    pub(crate) owner: Option<std::thread::ThreadId>,
    /// Resolution attempt holding the lease; wait edges target it.
    pub(crate) owner_attempt: Option<crate::wait_edges::AttemptIdentity>,
    /// Token of the attempt currently holding the building lease; 0 = none.
    pub(crate) owner_token: u64,
    pub(crate) next_owner_token: u64,
    /// Callers registered as waiting on the in-progress attempt, keyed by
    /// waiter token. An asynchronous waiter stores its waker so publication,
    /// lease release, and cancellation can wake it; a synchronous waiter
    /// stores `None` and parks on the condition variable.
    pub(crate) waiters: HashMap<u64, Option<Waker>>,
    /// Registered waiter tokens cancelled before the attempt published.
    pub(crate) cancelled_waiter_tokens: HashSet<u64>,
    pub(crate) next_waiter_token: u64,
}

pub(crate) struct SingletonSlot {
    pub(crate) state: Mutex<SingletonState>,
    pub(crate) condvar: std::sync::Condvar,
    /// Wait-graph coordinator this slot's leases belong to, used to retire
    /// wait edges when a lease publishes or ends. Set at freeze time; the
    /// slot's own coordinator is replaced by the registry's.
    pub(crate) coordinator: Mutex<Coordinator>,
}

/// Outcome of the atomic waiter-to-owner handoff.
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
                waiters: HashMap::new(),
                cancelled_waiter_tokens: HashSet::new(),
                next_waiter_token: 0,
            }),
            condvar: std::sync::Condvar::new(),
            coordinator: Mutex::new(Coordinator::new()),
        }
    }

    /// Adopts the frozen registry's wait-graph coordinator (called at freeze).
    pub(crate) fn set_coordinator(&self, coordinator: &Coordinator) {
        *self.coordinator.lock().unwrap_or_else(|p| p.into_inner()) = coordinator.clone();
    }

    /// Retires wait edges awaiting this slot's lease `token`.
    fn invalidate_edges(&self, token: u64) {
        self.coordinator
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .invalidate_edges_for_lease(LeaseKey {
                slot: self as *const SingletonSlot as usize,
                token,
            });
    }

    /// The lease key edges waiting on this slot's current attempt carry.
    fn lease_key(&self, state: &SingletonState) -> LeaseKey {
        LeaseKey {
            slot: self as *const SingletonSlot as usize,
            token: state.owner_token,
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, SingletonState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// Marks the slot building under a fresh owner token. The caller must
    /// hold the state lock and have already observed the slot idle.
    pub(crate) fn grant_building_lease(state: &mut SingletonState) -> u64 {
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
    /// The single state-lock hold observes the waiter's cancellation marker,
    /// ends its waiter registration, and grants the owner lease, with no lock
    /// release in between, so `cancel_waiter` — which takes the same lock —
    /// cannot interleave. The invariants on each side of that point are:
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
        // Linearization point (04.20).
        let mut guard = self.lock_state();
        if guard.building || guard.value.is_some() {
            return SingletonLeaseHandoff::Busy;
        }
        if guard.cancelled_waiter_tokens.contains(&waiter_token) {
            guard.waiters.remove(&waiter_token);
            guard.cancelled_waiter_tokens.remove(&waiter_token);
            return SingletonLeaseHandoff::Cancelled;
        }
        guard.waiters.remove(&waiter_token);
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
    /// no-op. The synchronous API exposes no cancellation trigger.
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "Retained for asynchronous waiter cancellation")
    )]
    pub(crate) fn cancel_waiter(&self, token: u64) {
        // Staged for the async execution boundary (05.15).
        let waker = {
            let mut guard = self.lock_state();
            match guard.waiters.get(&token).cloned() {
                Some(waker) => {
                    guard.cancelled_waiter_tokens.insert(token);
                    self.condvar.notify_all();
                    waker
                }
                None => None,
            }
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// Publishes a constructed singleton value and clears the attempt state.
    ///
    /// The caller must hold the state lock and the constructing lease for the
    /// slot. The value becomes visible to every resolver, the owner fields
    /// clear, wait edges targeting this lease are retired (their waits are
    /// satisfied), and the wakers of asynchronous waiters are returned so
    /// the caller wakes them after releasing the lock (never while holding
    /// it). The condition variable is notified for synchronous waiters.
    pub(crate) fn publish(
        &self,
        state: &mut SingletonState,
        value: Box<dyn core::any::Any + Send + Sync>,
    ) -> Vec<Waker> {
        self.invalidate_edges(state.owner_token);
        state.value = Some(value);
        state.building = false;
        state.owner = None;
        state.owner_attempt = None;
        state.owner_token = 0;
        state
            .waiters
            .iter_mut()
            .filter_map(|(_, waker)| waker.take())
            .collect()
    }
}

/// Ownership-aware building lease for one singleton attempt.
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
        let wakers: Vec<Waker> = {
            let mut guard = self.slot.lock_state();
            if guard.building && guard.owner_token == self.token {
                self.slot.invalidate_edges(guard.owner_token);
                guard.building = false;
                guard.owner = None;
                guard.owner_attempt = None;
                guard.owner_token = 0;
                let wakers: Vec<Waker> = guard
                    .waiters
                    .iter_mut()
                    .filter_map(|(_, waker)| waker.take())
                    .collect();
                self.slot.condvar.notify_all();
                wakers
            } else {
                Vec::new()
            }
        };
        for waker in wakers {
            waker.wake();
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
        guard.waiters.remove(&self.token);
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

/// Asynchronous counterpart of [`resolve_singleton_cached`].
///
/// The caller that observes the slot idle becomes the constructing owner:
/// the lease and the construction future live in this resolution future, so
/// dropping the future mid-construction releases the lease and wakes
/// waiters, exactly like a cooperative cancellation of the attempt. Other
/// callers register as waiters, store their waker in the slot, and return
/// `Poll::Pending` — polling never blocks the executor thread. Publication,
/// lease release, and waiter cancellation wake the stored wakers; a woken
/// waiter whose slot is idle again takes ownership through the same
/// waiter-to-owner handoff the synchronous loop uses, so a cancelled waiter
/// never constructs. Cross-task waits register the same wait-for edges as
/// the synchronous path, with this chain's attempt identity installed
/// during each poll.
#[allow(clippy::too_many_lines)]
/// Asynchronous singleton lease machine over the value actually stored in
/// the slot (`V`): typed resolution stores `Arc<T>`, the trait-binding
/// fallback stores `Arc<Trait>` directly so both share one cache entry.
pub(crate) fn resolve_singleton_async_cached_values<'a, V, E, B, F>(
    coordinator: &'a Coordinator,
    name: &'static str,
    cache: &'a SingletonSlot,
    build: B,
) -> impl Future<Output = Result<V, ResolveError<E>>> + Send + 'a
where
    V: 'static + Send + Sync + Clone,
    B: FnOnce() -> F + Send + 'a,
    F: Future<Output = Result<V, ResolveError<E>>> + Send + 'a,
{
    let (attempt_owned, identity) = match current_attempt() {
        Some(identity) => (None, identity),
        None => {
            let attempt = coordinator.attempt();
            let identity = attempt.identity();
            (Some(attempt), identity)
        }
    };
    let mut build = Some(build);
    let mut build_fut: Option<Pin<Box<F>>> = None;
    let mut lease: Option<SingletonLease<'a>> = None;
    let mut waiter: Option<SingletonWaiter<'a>> = None;
    let mut edge: Option<WaitEdge> = None;
    let mut edge_lease: Option<LeaseKey> = None;
    let mut finished = false;
    // Kept alive for the whole resolution so dropping the future removes
    // this chain's leftover wait edges, mirroring `AttemptScope`.
    let _attempt_owned = attempt_owned;
    std::future::poll_fn(move |cx| {
        if finished {
            return Poll::Pending;
        }
        let _installed = InstalledAttempt::install(&identity);
        loop {
            if let Some(mut future) = build_fut.take() {
                // The lease lives in the future between polls, but only
                // guards the constructor while this poll runs: an unwind
                // drops the temporary guard and releases the attempt (and
                // wakes waiters) even if the caller keeps this future. The
                // construction future is taken out so a completed one is
                // never polled again after `catch_unwind` resumes polling.
                let mut lease_guard = lease.take();
                let _frame = lease_guard.as_ref().map(|lease| {
                    enter_constructor(cache as *const SingletonSlot as usize, lease.token)
                });
                let polled = future.as_mut().poll(cx);
                if matches!(polled, Poll::Pending) {
                    lease = lease_guard.take();
                    build_fut = Some(future);
                }
                match polled {
                    Poll::Ready(Ok(value)) => {
                        let arc = value.clone();
                        let mut guard = cache.lock_state();
                        debug_assert!(
                            guard.building
                                && lease_guard
                                    .as_ref()
                                    .is_some_and(|lease| lease.token == guard.owner_token)
                        );
                        let wakers = cache.publish(
                            &mut guard,
                            Box::new(value) as Box<dyn core::any::Any + Send + Sync>,
                        );
                        if let Some(mut lease) = lease_guard.take() {
                            lease.disarm();
                        }
                        cache.condvar.notify_all();
                        drop(guard);
                        for waker in wakers {
                            waker.wake();
                        }
                        finished = true;
                        return Poll::Ready(Ok(arc));
                    }
                    Poll::Ready(Err(error)) => {
                        // Dropping the lease releases only this attempt and
                        // wakes the waiters for a retry.
                        lease_guard = None;
                        waiter = None;
                        edge = None;
                        finished = true;
                        return Poll::Ready(Err(error));
                    }
                    Poll::Pending => return Poll::Pending,
                }
            }

            let mut guard = cache.lock_state();
            if let Some(existing) = guard.value.as_ref() {
                let arc = existing
                    .downcast_ref::<V>()
                    .expect("singleton cache type matches descriptor")
                    .clone();
                drop(guard);
                waiter = None;
                edge = None;
                finished = true;
                return Poll::Ready(Ok(arc));
            }
            if let Some(registered) = &waiter
                && guard.cancelled_waiter_tokens.contains(&registered.token)
            {
                drop(guard);
                waiter = None;
                edge = None;
                finished = true;
                return Poll::Ready(Err(ResolveError::Cancelled { name }));
            }
            if guard.building {
                // Self-wait only when this poll is nested inside the
                // owner's constructor poll (its frame is on this thread's
                // constructor stack). Sibling branches share the parent
                // chain identity but poll sequentially after the owner's
                // frame popped, so they wait instead of falsely cycling.
                if guard.owner_attempt.as_ref().is_some_and(|owner| {
                    owner.is_same(&identity)
                        && in_constructor(cache as *const SingletonSlot as usize, guard.owner_token)
                }) {
                    drop(guard);
                    waiter = None;
                    edge = None;
                    finished = true;
                    return Poll::Ready(Err(ResolveError::Graph {
                        error: graph::DependencyGraphError::Cycle { path: vec![name] },
                    }));
                }
                if waiter.is_none() {
                    guard.next_waiter_token += 1;
                    let token = guard.next_waiter_token;
                    guard.waiters.insert(token, None);
                    waiter = Some(SingletonWaiter { slot: cache, token });
                }
                let token = waiter.as_ref().expect("waiter registered").token;
                guard.waiters.insert(token, Some(cx.waker().clone()));
                if let Some(owner_attempt) = guard.owner_attempt.clone()
                    && !owner_attempt.is_same(&identity)
                {
                    // Refresh a stale edge: when the waited-on lease ends
                    // (publish/failure) and a retry under the same attempt
                    // takes a new token, the old edge is inactive and cycle
                    // detection would miss this live wait. Track the lease,
                    // not just the attempt, and re-register on token change.
                    let current_lease = cache.lease_key(&guard);
                    if edge_lease.is_some_and(|lease| lease != current_lease) {
                        edge = None;
                        edge_lease = None;
                    }
                    if edge.is_none() {
                        match coordinator.wait_for(&identity, &owner_attempt, name, current_lease) {
                            Ok(registered) => {
                                edge = Some(registered);
                                edge_lease = Some(current_lease);
                            }
                            Err(WaitError::Cycle { path }) => {
                                drop(guard);
                                waiter = None;
                                edge = None;
                                edge_lease = None;
                                finished = true;
                                return Poll::Ready(Err(ResolveError::Graph {
                                    error: graph::DependencyGraphError::Cycle { path },
                                }));
                            }
                            Err(WaitError::Foreign) => {}
                        }
                    }
                }
                return Poll::Pending;
            }

            // The slot is idle: become the constructing owner under the
            // lock already held, ending any waiter registration in the same
            // hold (the cancellation check above ran first, so a cancelled
            // waiter never reaches this grant).
            let taken_waiter = waiter.take();
            if let Some(registered) = &taken_waiter {
                guard.waiters.remove(&registered.token);
                guard.cancelled_waiter_tokens.remove(&registered.token);
            }
            let token = SingletonSlot::grant_building_lease(&mut guard);
            lease = Some(SingletonLease {
                slot: cache,
                token,
                armed: true,
            });
            drop(guard);
            drop(taken_waiter);
            edge = None;
            edge_lease = None;
            let make = build.take().expect("singleton constructor runs once");
            build_fut = Some(Box::pin(make()));
            // Loop to poll the construction future in this same poll.
        }
    })
}

/// Typed asynchronous singleton resolution: builds `T` once and shares the
/// resulting `Arc<T>` through the slot (wrapping the value machine above).
pub(crate) fn resolve_singleton_async_cached<'a, T, E, B, F>(
    coordinator: &'a Coordinator,
    name: &'static str,
    cache: &'a SingletonSlot,
    build: B,
) -> impl Future<Output = Result<Arc<T>, ResolveError<E>>> + Send + 'a
where
    T: 'static + Send + Sync,
    B: FnOnce() -> F + Send + 'a,
    F: Future<Output = Result<T, ResolveError<E>>> + Send + 'a,
{
    let build = move || {
        let inner = build();
        async move { inner.await.map(|value| Arc::new(value)) }
    };
    resolve_singleton_async_cached_values::<Arc<T>, E, _, _>(coordinator, name, cache, build)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wait_edges::Coordinator;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    fn state(slot: &SingletonSlot) -> std::sync::MutexGuard<'_, SingletonState> {
        slot.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    #[test]
    fn stale_lease_drop_does_not_steal_the_active_lease() {
        let slot = SingletonSlot::new();
        let lease_a = slot.try_begin_lease().expect("idle slot grants a lease");
        let token_a = lease_a.token;
        drop(lease_a);
        assert!(!state(&slot).building, "dropped lease releases its slot");

        let lease_b = slot
            .try_begin_lease()
            .expect("released slot grants a lease");
        assert_ne!(lease_b.token, token_a);
        // A stale guard for the finished attempt must not clear the new
        // owner's lease when it is dropped late.
        drop(SingletonLease {
            slot: &slot,
            token: token_a,
            armed: true,
        });
        let guard = state(&slot);
        assert!(guard.building, "active lease survives a stale lease drop");
        assert_eq!(guard.owner_token, lease_b.token);
        drop(guard);

        drop(lease_b);
        let guard = state(&slot);
        assert!(!guard.building);
        assert_eq!(guard.owner_token, 0);
    }

    #[test]
    fn stale_lease_drop_does_not_clear_a_published_value() {
        let slot = SingletonSlot::new();
        let mut lease = slot.try_begin_lease().expect("idle slot grants a lease");
        let token = lease.token;
        {
            let mut guard = state(&slot);
            guard.value = Some(Box::new(7_u32) as Box<dyn core::any::Any + Send + Sync>);
            guard.building = false;
            guard.owner_token = 0;
        }
        lease.disarm();
        drop(SingletonLease {
            slot: &slot,
            token,
            armed: true,
        });
        let guard = state(&slot);
        assert!(
            guard.value.is_some(),
            "published value survives a stale drop"
        );
        assert!(!guard.building);
    }

    #[test]
    fn waiter_guard_drop_deregisters_without_touching_the_lease() {
        let slot = SingletonSlot::new();
        let lease = slot.try_begin_lease().expect("idle slot grants a lease");
        {
            let mut guard = state(&slot);
            guard.waiters.insert(41, None);
        }
        drop(SingletonWaiter {
            slot: &slot,
            token: 41,
        });
        let guard = state(&slot);
        assert!(guard.waiters.is_empty());
        assert!(guard.cancelled_waiter_tokens.is_empty());
        assert!(guard.building, "waiter cleanup never touches the lease");
        assert_eq!(guard.owner_token, lease.token);
    }

    #[test]
    fn cancelled_waiter_returns_without_stealing_the_lease_and_survivor_publishes() {
        let slot = Arc::new(SingletonSlot::new());
        let builds = Arc::new(AtomicUsize::new(0));
        let (entered_tx, entered_rx) = mpsc::channel::<()>();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let (results_tx, results_rx) =
            mpsc::channel::<Result<Arc<u32>, ResolveError<&'static str>>>();

        let owner_slot = Arc::clone(&slot);
        let owner_builds = Arc::clone(&builds);
        let owner = std::thread::spawn(move || {
            let coordinator = Coordinator::new();
            resolve_singleton_cached(&coordinator, "svc", &owner_slot, move || {
                entered_tx.send(()).expect("test observes the owner");
                release_rx.recv().expect("test releases the owner");
                owner_builds.fetch_add(1, Ordering::SeqCst);
                Ok::<u32, ResolveError<&'static str>>(9)
            })
        });
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("owner blocks inside its constructor");

        for _ in 0..2 {
            let waiter_slot = Arc::clone(&slot);
            let waiter_tx = results_tx.clone();
            std::thread::spawn(move || {
                let coordinator = Coordinator::new();
                let result = resolve_singleton_cached(&coordinator, "svc", &waiter_slot, || {
                    panic!("a waiter must not construct while the owner is active")
                });
                waiter_tx.send(result).expect("test observes the waiter");
            });
        }
        drop(results_tx);

        // Poll the slot's own registration predicate (not a sleep): both
        // waiters are parked before the test cancels exactly one of them.
        let deadline = Instant::now() + Duration::from_secs(5);
        let cancelled_token = loop {
            let guard = state(&slot);
            if guard.waiters.len() == 2 {
                break *guard.waiters.keys().next().expect("two waiters");
            }
            drop(guard);
            assert!(Instant::now() < deadline, "both waiters must park");
            std::thread::yield_now();
        };
        slot.cancel_waiter(cancelled_token);

        // The survivor cannot complete before the owner is released, so the
        // first result must be the cancelled waiter's.
        let first = results_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("cancelled waiter returns");
        assert!(
            matches!(first, Err(ResolveError::Cancelled { name: "svc" })),
            "cancelled waiter observes cancellation: {first:?}"
        );
        {
            let guard = state(&slot);
            assert!(guard.building, "cancelled waiter kept the owner's lease");
            assert!(guard.value.is_none());
            assert_eq!(guard.waiters.len(), 1, "only the survivor waits");
            assert!(guard.cancelled_waiter_tokens.is_empty());
        }

        release_tx.send(()).expect("release the owner");
        let second = results_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("surviving waiter completes");
        let owner_result = owner.join().expect("owner thread finished");
        let survivor = second.expect("surviving waiter receives the instance");
        let owner_arc = owner_result.expect("owner publishes");
        assert!(Arc::ptr_eq(&survivor, &owner_arc));
        assert_eq!(*survivor, 9);
        assert_eq!(
            builds.load(Ordering::SeqCst),
            1,
            "only the owner constructed; cancellation built nothing"
        );

        let guard = state(&slot);
        assert!(!guard.building);
        assert!(guard.value.is_some());
        assert!(guard.waiters.is_empty());
        assert!(guard.cancelled_waiter_tokens.is_empty());
        drop(guard);

        // Cancelling a token that is no longer registered is a no-op: the
        // published value and the idle slot are untouched.
        slot.cancel_waiter(cancelled_token);
        let guard = state(&slot);
        assert!(guard.value.is_some());
        assert!(guard.waiters.is_empty());
        assert!(guard.cancelled_waiter_tokens.is_empty());
    }

    #[test]
    fn only_one_racing_attempt_can_take_the_lease() {
        let slot = SingletonSlot::new();
        let lease = slot.try_begin_lease().expect("idle slot grants a lease");
        assert!(
            slot.try_begin_lease().is_none(),
            "a second racing attempt must not become owner"
        );
        assert_eq!(
            state(&slot).owner_token,
            lease.token,
            "the active lease is unchanged"
        );
        drop(lease);
        assert!(
            slot.try_begin_lease().is_some(),
            "the released slot grants the lease again"
        );
    }

    #[test]
    fn cancelled_waiter_never_becomes_the_owner_after_owner_failure() {
        // Deterministic white-box schedule: a preset owner holds the lease
        // with token 7 already cancelled for the next registration; the
        // waiter parks under that token, then the owner fails (slot idle).
        // Constructing would steal the retry the cancellation meant to skip.
        let slot = Arc::new(SingletonSlot::new());
        {
            let mut guard = state(&slot);
            guard.building = true;
            guard.owner = Some(std::thread::current().id());
            guard.owner_token = 99;
            guard.next_waiter_token = 6;
            guard.cancelled_waiter_tokens.insert(7);
        }
        let waiter_slot = Arc::clone(&slot);
        let (done_tx, done_rx) = mpsc::channel();
        let waiter = std::thread::spawn(move || {
            let coordinator = Coordinator::new();
            let result = resolve_singleton_cached::<u32, &'static str>(
                &coordinator,
                "svc",
                &waiter_slot,
                || panic!("a cancelled waiter must not construct"),
            );
            done_tx.send(result).expect("test observes the waiter");
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if state(&slot).waiters.contains_key(&7) {
                break;
            }
            assert!(Instant::now() < deadline, "waiter must register token 7");
            std::thread::yield_now();
        }
        {
            // The owner fails without publishing: slot idle, waiters woken.
            let mut guard = state(&slot);
            guard.building = false;
            guard.owner = None;
            guard.owner_token = 0;
            slot.condvar.notify_all();
        }
        let result = done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("waiter returns after owner failure");
        waiter.join().expect("waiter thread finished");
        assert!(
            matches!(result, Err(ResolveError::Cancelled { name: "svc" })),
            "{result:?}"
        );
        let guard = state(&slot);
        assert!(!guard.building);
        assert!(guard.value.is_none());
        assert!(guard.waiters.is_empty(), "waiter deregistered on return");
        assert!(guard.cancelled_waiter_tokens.is_empty());
    }

    #[test]
    fn waiter_token_is_deregistered_when_the_waiter_becomes_owner() {
        // Owner1 fails; waiter W transitions to owner. Registration must end
        // at that transition, so cancelling W's old token during its own
        // build is a no-op and W publishes normally (verifier probe B1).
        let slot = Arc::new(SingletonSlot::new());
        let (entered_tx, entered_rx) = mpsc::channel::<()>();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let owner_slot = Arc::clone(&slot);
        let owner1 = std::thread::spawn(move || {
            let coordinator = Coordinator::new();
            resolve_singleton_cached::<u32, &'static str>(
                &coordinator,
                "svc",
                &owner_slot,
                move || {
                    entered_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                    Err::<u32, ResolveError<&'static str>>(ResolveError::Constructor("owner1"))
                },
            )
        });
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("owner1 in build");
        let (w_in_tx, w_in_rx) = mpsc::channel::<()>();
        let (w_rel_tx, w_rel_rx) = mpsc::channel::<()>();
        let w_slot = Arc::clone(&slot);
        let w = std::thread::spawn(move || {
            let coordinator = Coordinator::new();
            resolve_singleton_cached::<u32, &'static str>(&coordinator, "svc", &w_slot, move || {
                w_in_tx.send(()).unwrap();
                w_rel_rx.recv().unwrap();
                Ok::<u32, ResolveError<&'static str>>(77)
            })
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        let w_token = loop {
            let guard = state(&slot);
            if let Some(token) = guard.waiters.keys().next().copied() {
                break token;
            }
            drop(guard);
            assert!(Instant::now() < deadline, "W must register");
            std::thread::yield_now();
        };
        release_tx.send(()).unwrap();
        w_in_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("W owns and builds");
        {
            let guard = state(&slot);
            assert!(guard.building);
            assert!(
                !guard.waiters.contains_key(&w_token),
                "waiter registration must end at ownership transition"
            );
        }
        slot.cancel_waiter(w_token);
        w_rel_tx.send(()).unwrap();
        assert_eq!(*w.join().expect("W finished").expect("W publishes"), 77);
        let _ = owner1.join();
    }

    #[test]
    fn cancellation_between_observation_and_handoff_wins_without_a_lease() {
        // Issue #181 regression schedule, forced deterministically at the
        // internal handoff boundary: the old code observed "not cancelled"
        // after taking the lease, released the lock, and only then dropped
        // the waiter registration — a cancellation landing in between
        // inserted its marker and the cleanup erased it, so the cancelled
        // attempt constructed anyway. Here the cancellation lands after the
        // observation and before the transition, exactly in that window.
        let slot = SingletonSlot::new();
        let waiter = SingletonWaiter {
            slot: &slot,
            token: 7,
        };
        {
            let mut guard = state(&slot);
            guard.waiters.insert(7, None);
        }
        assert!(
            !state(&slot).cancelled_waiter_tokens.contains(&7),
            "the pre-handoff observation sees no cancellation yet"
        );
        slot.cancel_waiter(7);

        assert!(
            matches!(
                slot.try_begin_lease_for_waiter(7),
                SingletonLeaseHandoff::Cancelled
            ),
            "cancellation before the handoff must win"
        );
        // No lease was granted, so the caller cannot reach the constructor:
        // the slot is untouched and the registration ended at the decision.
        let guard = state(&slot);
        assert!(!guard.building);
        assert_eq!(guard.owner_token, 0);
        assert!(
            guard.waiters.is_empty(),
            "registration ends at the handoff decision"
        );
        assert!(guard.cancelled_waiter_tokens.is_empty());
        drop(guard);
        // The caller's late guard drop is a harmless no-op removal now.
        drop(waiter);
        // The slot is not wedged: a fresh caller can still take the lease.
        let lease = slot
            .try_begin_lease()
            .expect("idle slot grants a lease after a cancelled handoff");
        drop(lease);
        assert!(!state(&slot).building);
    }

    #[test]
    fn cancellation_after_handoff_is_a_noop_for_the_new_owner() {
        // The other side of the linearization point: once the handoff grants
        // the lease, the registration is already gone in the same lock hold,
        // so a late cancellation finds nothing to record and cannot steal
        // or poison the new owner's lease (owner-token protection intact).
        let slot = SingletonSlot::new();
        {
            let mut guard = state(&slot);
            guard.waiters.insert(7, None);
        }
        let SingletonLeaseHandoff::Acquired(lease) = slot.try_begin_lease_for_waiter(7) else {
            panic!("idle, uncancelled waiter must take the lease");
        };
        {
            let guard = state(&slot);
            assert!(guard.building);
            assert_eq!(guard.owner_token, lease.token);
            assert!(
                guard.waiters.is_empty(),
                "registration ends in the same lock hold that grants the lease"
            );
            assert!(guard.cancelled_waiter_tokens.is_empty());
        }
        slot.cancel_waiter(7);
        let guard = state(&slot);
        assert!(
            guard.building,
            "late cancellation cannot steal the new owner's lease"
        );
        assert_eq!(guard.owner_token, lease.token);
        assert!(
            guard.cancelled_waiter_tokens.is_empty(),
            "a late cancel records nothing"
        );
        drop(guard);

        drop(lease);
        assert!(!state(&slot).building, "the owner lease releases normally");
    }

    #[test]
    fn busy_handoff_keeps_the_waiter_registered() {
        // A handoff that finds the slot busy decides nothing: the waiter
        // stays registered so its loop can park again and observe the
        // attempt's outcome instead of losing its place.
        let slot = SingletonSlot::new();
        let lease = slot.try_begin_lease().expect("idle slot grants a lease");
        {
            let mut guard = state(&slot);
            guard.waiters.insert(7, None);
        }
        assert!(matches!(
            slot.try_begin_lease_for_waiter(7),
            SingletonLeaseHandoff::Busy
        ));
        let guard = state(&slot);
        assert!(
            guard.waiters.contains_key(&7),
            "a busy handoff must not deregister the waiter"
        );
        assert_eq!(guard.owner_token, lease.token);
        drop(guard);
        drop(lease);
    }

    #[test]
    fn stale_lease_after_handoff_does_not_clear_the_new_owner() {
        // S7 across the handoff: a lease from the previous attempt dropped
        // after the handoff granted a fresh token must not clear the new
        // owner's state.
        let slot = SingletonSlot::new();
        let stale = slot.try_begin_lease().expect("idle grants");
        let stale_token = stale.token;
        drop(stale);
        {
            let mut guard = state(&slot);
            guard.waiters.insert(7, None);
        }
        let SingletonLeaseHandoff::Acquired(lease) = slot.try_begin_lease_for_waiter(7) else {
            panic!("idle uncancelled waiter takes lease");
        };
        drop(SingletonLease {
            slot: &slot,
            token: stale_token,
            armed: true,
        });
        let guard = state(&slot);
        assert!(guard.building, "stale lease must not clear handoff owner");
        assert_eq!(guard.owner_token, lease.token);
        drop(guard);
        drop(lease);
        assert!(!state(&slot).building);
    }

    #[test]
    fn busy_handoff_preserves_cancellation_until_the_slot_is_idle() {
        // Busy decides nothing on either busy branch (active owner or
        // published value): registration and cancellation marker survive, so
        // the loop can still observe the cancellation; once idle, the same
        // token hands off as Cancelled.
        let slot = SingletonSlot::new();
        let lease = slot.try_begin_lease().expect("idle grants");
        {
            let mut guard = state(&slot);
            guard.waiters.insert(7, None);
        }
        slot.cancel_waiter(7);
        assert!(matches!(
            slot.try_begin_lease_for_waiter(7),
            SingletonLeaseHandoff::Busy
        ));
        {
            let guard = state(&slot);
            assert!(guard.waiters.contains_key(&7), "busy keeps registration");
            assert!(
                guard.cancelled_waiter_tokens.contains(&7),
                "busy keeps marker for loop-top"
            );
            assert!(guard.building);
            assert_eq!(guard.owner_token, lease.token);
        }
        drop(lease);
        assert!(matches!(
            slot.try_begin_lease_for_waiter(7),
            SingletonLeaseHandoff::Cancelled
        ));
        {
            let guard = state(&slot);
            assert!(!guard.building);
            assert_eq!(guard.owner_token, 0);
            assert!(guard.waiters.is_empty());
            assert!(guard.cancelled_waiter_tokens.is_empty());
        }
        {
            let mut guard = state(&slot);
            guard.value = Some(Box::new(1_u32) as Box<dyn core::any::Any + Send + Sync>);
            guard.waiters.insert(9, None);
        }
        slot.cancel_waiter(9);
        assert!(matches!(
            slot.try_begin_lease_for_waiter(9),
            SingletonLeaseHandoff::Busy
        ));
        let guard = state(&slot);
        assert!(guard.waiters.contains_key(&9));
        assert!(guard.cancelled_waiter_tokens.contains(&9));
        assert!(guard.value.is_some());
    }

    #[test]
    fn duplicate_and_foreign_cancellation_do_not_poison_another_waiter() {
        // Cancellation is token-scoped: duplicate cancels and a cancel for a
        // foreign token record nothing for other waiters, whose handoff is
        // unaffected; the cancelled waiter still hands off as Cancelled once
        // the slot is idle.
        let slot = SingletonSlot::new();
        {
            let mut guard = state(&slot);
            guard.waiters.insert(7, None);
            guard.waiters.insert(8, None);
        }
        slot.cancel_waiter(8);
        slot.cancel_waiter(8);
        slot.cancel_waiter(999);
        let SingletonLeaseHandoff::Acquired(lease) = slot.try_begin_lease_for_waiter(7) else {
            panic!("foreign/duplicate cancel must not poison waiter 7");
        };
        {
            let guard = state(&slot);
            assert!(guard.building);
            assert_eq!(guard.owner_token, lease.token);
            assert!(guard.waiters.contains_key(&8));
            assert!(guard.cancelled_waiter_tokens.contains(&8));
            assert!(!guard.cancelled_waiter_tokens.contains(&7));
        }
        drop(lease);
        assert!(matches!(
            slot.try_begin_lease_for_waiter(8),
            SingletonLeaseHandoff::Cancelled
        ));
        let guard = state(&slot);
        assert!(!guard.building);
        assert!(guard.waiters.is_empty());
        assert!(guard.cancelled_waiter_tokens.is_empty());
    }

    #[test]
    fn async_waiter_refreshes_edge_to_replacement_owner() {
        use crate::singleton_slot::resolve_singleton_async_cached_values;
        use crate::wait_edges::{AttemptScope, LeaseKey, WaitError, current_attempt};
        use std::future::Future;
        use std::pin::Pin;
        use std::sync::Arc;
        use std::task::{Context, Poll, Waker};

        async fn pending_build() -> Result<Arc<u32>, crate::ResolveError<std::convert::Infallible>>
        {
            std::future::pending().await
        }

        fn poll_pending<F: Future>(future: &mut Pin<Box<F>>) {
            match future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
            {
                Poll::Pending => {}
                Poll::Ready(_) => panic!("gated build must stay pending"),
            }
        }

        let coordinator = Coordinator::new();
        let slot = SingletonSlot::new();

        let (id_a, mut owner_a) = {
            let _scope = AttemptScope::enter(&coordinator);
            (
                current_attempt().expect("attempt a"),
                Box::pin(resolve_singleton_async_cached_values(
                    &coordinator,
                    "svc",
                    &slot,
                    pending_build,
                )),
            )
        };
        poll_pending(&mut owner_a);

        let (id_b, mut waiter_b) = {
            let _scope = AttemptScope::enter(&coordinator);
            (
                current_attempt().expect("attempt b"),
                Box::pin(resolve_singleton_async_cached_values(
                    &coordinator,
                    "svc",
                    &slot,
                    pending_build,
                )),
            )
        };
        poll_pending(&mut waiter_b);

        drop(owner_a);

        let (id_c, mut owner_c) = {
            let _scope = AttemptScope::enter(&coordinator);
            (
                current_attempt().expect("attempt c"),
                Box::pin(resolve_singleton_async_cached_values(
                    &coordinator,
                    "svc",
                    &slot,
                    pending_build,
                )),
            )
        };
        poll_pending(&mut owner_c);
        drop(id_a);

        poll_pending(&mut waiter_b);

        let res = coordinator.wait_for(&id_c, &id_b, "svc", LeaseKey { slot: 0, token: 0 });
        assert!(
            matches!(res, Err(WaitError::Cycle { .. })),
            "waiter edge must have refreshed to the replacement owner"
        );
        drop(owner_c);
    }
}
