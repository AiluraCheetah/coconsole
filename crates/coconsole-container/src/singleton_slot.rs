//! Singleton slot state, owner lease, waiter registration, and the shared
//! coordination used by typed and erased singleton resolution (04.14-04.16).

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
                waiters: HashMap::new(),
                cancelled_waiter_tokens: HashSet::new(),
                next_waiter_token: 0,
            }),
            condvar: std::sync::Condvar::new(),
            coordinator: Mutex::new(Coordinator::new()),
        }
    }

    /// Adopt the frozen registry's wait-graph coordinator (called at freeze).
    pub(crate) fn set_coordinator(&self, coordinator: &Coordinator) {
        *self.coordinator.lock().unwrap_or_else(|p| p.into_inner()) = coordinator.clone();
    }

    /// Retire wait edges awaiting this slot's lease `token`.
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
    /// no-op. Staged for the async execution boundary (05.15); the
    /// synchronous API exposes no cancellation trigger yet.
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "Staged for the async execution boundary (05.15)")
    )]
    pub(crate) fn cancel_waiter(&self, token: u64) {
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
