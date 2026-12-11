//! Singleton slot state, owner lease, waiter registration, and the shared
//! coordination used by typed and erased singleton resolution.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};
use std::task::Waker;

use crate::wait_edges::{Coordinator, LeaseKey};

mod lease;
mod resolve;
mod resolve_async;
mod waiter;

pub(crate) use lease::{SingletonLease, SingletonLeaseHandoff};
pub(crate) use resolve::resolve_singleton_cached;
pub(crate) use resolve_async::resolve_singleton_async_cached;
pub(crate) use waiter::SingletonWaiter;

/// Mutable slot state; accessed only under the state mutex.
pub(crate) struct SingletonState {
    /// Published singleton instance, once constructed.
    pub(crate) value: Option<Box<dyn core::any::Any + Send + Sync>>,
    /// Whether an attempt currently holds the building lease.
    pub(crate) building: bool,
    /// Thread constructing the in-progress attempt, if any.
    pub(crate) owner: Option<std::thread::ThreadId>,
    /// Resolution attempt holding the lease; wait edges target it.
    pub(crate) owner_attempt: Option<crate::wait_edges::AttemptIdentity>,
    /// Token of the attempt currently holding the building lease; 0 = none.
    pub(crate) owner_token: u64,
    /// Next owner lease token to hand out.
    pub(crate) next_owner_token: u64,
    /// Callers registered as waiting on the in-progress attempt, keyed by
    /// waiter token. An asynchronous waiter stores its waker so publication,
    /// lease release, and cancellation can wake it; a synchronous waiter
    /// stores `None` and parks on the condition variable.
    pub(crate) waiters: HashMap<u64, Option<Waker>>,
    /// Registered waiter tokens cancelled before the attempt published.
    pub(crate) cancelled_waiter_tokens: HashSet<u64>,
    /// Next waiter registration token to hand out.
    pub(crate) next_waiter_token: u64,
}

/// One service's singleton cache slot and its coordination state.
pub(crate) struct SingletonSlot {
    /// Mutex-guarded slot state.
    pub(crate) state: Mutex<SingletonState>,
    /// Synchronous waiters park here until publication or lease release.
    pub(crate) condvar: std::sync::Condvar,
    /// Wait-graph coordinator this slot's leases belong to, used to retire
    /// wait edges when a lease publishes or ends. Set at freeze time; the
    /// slot's own coordinator is replaced by the registry's.
    pub(crate) coordinator: Mutex<Coordinator>,
}

impl SingletonSlot {
    /// Creates an idle slot with its own coordinator (replaced at freeze).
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

    /// Locks the slot state, recovering from a poisoned mutex: a panicked
    /// constructor must not wedge the slot for later attempts.
    fn lock_state(&self) -> MutexGuard<'_, SingletonState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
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
