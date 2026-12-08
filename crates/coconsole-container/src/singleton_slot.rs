//! Singleton slot state, owner lease, waiter registration, and the shared
//! coordination used by typed and erased singleton resolution (04.14-04.16).

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::graph;
use crate::registry::ResolveError;

pub(crate) struct SingletonState {
    pub(crate) value: Option<Box<dyn core::any::Any + Send + Sync>>,
    pub(crate) building: bool,
    pub(crate) owner: Option<std::thread::ThreadId>,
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

impl SingletonSlot {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(SingletonState {
                value: None,
                building: false,
                owner: None,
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

    /// Takes the building lease for a new attempt on this slot, atomically
    /// with observing the slot idle: returns `None` when the slot already
    /// has an owner or a published value, so two racing callers can never
    /// both become owners.
    pub(crate) fn try_begin_lease(&self) -> Option<SingletonLease<'_>> {
        let mut guard = self.lock_state();
        if guard.building || guard.value.is_some() {
            return None;
        }
        guard.next_owner_token += 1;
        let token = guard.next_owner_token;
        guard.building = true;
        guard.owner = Some(std::thread::current().id());
        guard.owner_token = token;
        Some(SingletonLease {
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
pub(crate) fn resolve_singleton_cached<T, E>(
    name: &'static str,
    cache: &SingletonSlot,
    build: impl FnOnce() -> Result<T, ResolveError<E>>,
) -> Result<Arc<T>, ResolveError<E>>
where
    T: 'static + Send + Sync,
{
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
            guard = cache
                .condvar
                .wait(guard)
                .unwrap_or_else(|poison| poison.into_inner());
            continue;
        }

        // Become the constructing owner without holding the state lock during
        // the user constructor. The lease guard releases this attempt on
        // every exit path, including panic unwinding. Racing callers that
        // lose the lease simply loop back and wait.
        drop(guard);
        let Some(mut lease) = cache.try_begin_lease() else {
            continue;
        };
        // A cancellation that landed while this caller was winning the lease
        // still wins over building: return through the lease (releasing it)
        // instead of constructing. Otherwise the waiter registration ends
        // at the ownership transition below, so a later cancel of this
        // token is a clean no-op rather than a flag recorded and ignored.
        let cancelled_after_lease = waiter.as_ref().is_some_and(|registered| {
            cache
                .lock_state()
                .cancelled_waiter_tokens
                .contains(&registered.token)
        });
        if cancelled_after_lease {
            return Err(ResolveError::Cancelled { name });
        }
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
        guard.owner_token = 0;
        lease.disarm();
        cache.condvar.notify_all();
        drop(guard);
        return Ok(arc);
    }
}
