//! Owned runtime wait-edge protocol for dependency resolution.
//!
//! One resolution chain owns one attempt identity, reused by nested resolution
//! on the same thread. A chain waiting on an in-progress singleton registers at
//! most one outbound wait edge at a time (it is blocked while the edge is
//! live), so inserting the edge before parking and walking the wait-for graph
//! from the owner detects cross-task cycles before they can deadlock.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum WaitError {
    /// Inserting this wait would close a cycle; the path names each waited
    /// service in order, starting and ending with the edge's own key.
    Cycle { path: Vec<&'static str> },
    /// The attempts belong to different coordinators (nested registries), so
    /// they cannot share a wait-for graph.
    Foreign,
}

#[derive(Clone)]
struct Shared {
    state: Arc<Mutex<State>>,
    next_edge: Arc<AtomicU64>,
}

/// Identity of the lease a wait edge awaits: the owning slot plus the lease
/// token granted for that attempt. Edges are retired per lease, not per
/// attempt, so publishing a nested singleton cannot deactivate a live wait
/// on a sibling singleton owned by the same attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LeaseKey {
    pub(crate) slot: usize,
    pub(crate) token: u64,
}

struct State {
    edges: HashMap<u64, (u64, u64, &'static str, LeaseKey)>,
    /// Edges whose waited-on lease has ended (published or released). They
    /// stay registered until their waiter drops them, but cycle detection
    /// must skip them: the wait they described is already satisfied.
    inactive_edges: HashSet<u64>,
}

pub(crate) struct Coordinator {
    shared: Shared,
    next_attempt: Arc<AtomicU64>,
}

impl Coordinator {
    pub(crate) fn new() -> Self {
        Self {
            shared: Shared {
                state: Arc::new(Mutex::new(State {
                    edges: HashMap::new(),
                    inactive_edges: HashSet::new(),
                })),
                next_edge: Arc::new(AtomicU64::new(0)),
            },
            next_attempt: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Starts one resolution chain. Nested resolution on the same thread keeps
    /// the enclosing attempt instead of starting another.
    pub(crate) fn attempt(&self) -> Attempt {
        let id = self.next_attempt.fetch_add(1, Ordering::Relaxed) + 1;
        Attempt {
            id,
            shared: self.shared.clone(),
        }
    }

    /// Registers a wait edge from the waiting attempt to the owning attempt.
    ///
    /// The caller must hold the waited slot's state lock while calling this and
    /// while parking, so the owner cannot publish between the edge insertion and
    /// the wait. The returned guard removes the edge when dropped.
    pub(crate) fn wait_for(
        &self,
        from: &AttemptIdentity,
        to: &AttemptIdentity,
        key: &'static str,
        lease: LeaseKey,
    ) -> Result<WaitEdge, WaitError> {
        if !Arc::ptr_eq(&from.shared.state, &self.shared.state)
            || !Arc::ptr_eq(&to.shared.state, &self.shared.state)
        {
            return Err(WaitError::Foreign);
        }

        let edge_id = self.shared.next_edge.fetch_add(1, Ordering::Relaxed) + 1;
        let mut state = self
            .shared
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(mut path) = cycle_path(&state, to.id, from.id) {
            path.insert(0, key);
            path.push(key);
            return Err(WaitError::Cycle { path });
        }
        state.edges.insert(edge_id, (from.id, to.id, key, lease));
        drop(state);
        Ok(WaitEdge {
            edge_id,
            shared: self.shared.clone(),
        })
    }

    /// Marks every edge awaiting `lease` inactive: that lease has published
    /// or ended, so no cycle can pass through those edges anymore. Edges
    /// awaiting other leases of the same attempt stay active. Edges stay in
    /// the map until dropped by their waiters.
    pub(crate) fn invalidate_edges_for_lease(&self, lease: LeaseKey) {
        let mut state = self
            .shared
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let stale: Vec<u64> = state
            .edges
            .iter()
            .filter(|(_, (_, _, _, waited_on))| *waited_on == lease)
            .map(|(edge_id, _)| *edge_id)
            .collect();
        for edge_id in stale {
            state.inactive_edges.insert(edge_id);
        }
    }

    #[cfg(test)]
    fn wait_edge_count(&self) -> usize {
        self.shared.state.lock().unwrap().edges.len()
    }
}

impl Clone for Coordinator {
    fn clone(&self) -> Self {
        Self {
            shared: self.shared.clone(),
            next_attempt: Arc::clone(&self.next_attempt),
        }
    }
}

/// One live resolution chain. Dropping it removes any edge still attributed
/// to it (for example after an unwinding constructor).
pub(crate) struct Attempt {
    id: u64,
    shared: Shared,
}

impl Attempt {
    /// The shareable node identity recorded by slots this chain owns.
    pub(crate) fn identity(&self) -> AttemptIdentity {
        AttemptIdentity {
            id: self.id,
            shared: self.shared.clone(),
        }
    }
}

impl Drop for Attempt {
    fn drop(&mut self) {
        let mut state = self
            .shared
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let stale: Vec<u64> = state
            .edges
            .iter()
            .filter(|(_, (from, to, _, _))| *from == self.id || *to == self.id)
            .map(|(id, _)| *id)
            .collect();
        for id in stale {
            state.edges.remove(&id);
            state.inactive_edges.remove(&id);
        }
    }
}

/// Cheap copy of an attempt's node identity, stored by owned singleton slots.
#[derive(Clone)]
pub(crate) struct AttemptIdentity {
    id: u64,
    shared: Shared,
}

impl AttemptIdentity {
    /// Whether both identities name the same attempt node in the same graph.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        self.id == other.id && Arc::ptr_eq(&self.shared.state, &other.shared.state)
    }
}

pub(crate) struct WaitEdge {
    edge_id: u64,
    shared: Shared,
}

impl Drop for WaitEdge {
    fn drop(&mut self) {
        let mut state = self
            .shared
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.edges.remove(&self.edge_id);
        state.inactive_edges.remove(&self.edge_id);
    }
}

thread_local! {
    /// Ambient ancestry of the resolution chain running on this thread:
    /// outermost first. Synchronous resolution uses a single entry (nested
    /// calls reuse it); asynchronous polls may push a second identity when a
    /// future created elsewhere is polled inside another chain, which is how
    /// a self-wait is told apart from a concurrent sibling branch.
    static CURRENT_ATTEMPT: RefCell<Vec<AttemptIdentity>> = const { RefCell::new(Vec::new()) };
    /// Depth of the live resolution chain on this thread.
    ///
    /// Singleton construction already bounded by the attempt machinery;
    /// transient construction resolves through the descriptor invoker
    /// directly, so without this counter a self-reentrant transient
    /// constructor (no declared dependency, hence invisible to static
    /// validation) recurses until the stack overflows.
    static RESOLUTION_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Maximum nested resolution depth one chain may reach before resolution
/// fails as a cycle. Deep enough for any declared chain the static validator
/// accepts, shallow enough to stop reentrant recursion well before the
/// thread stack overflows.
pub(crate) const MAX_RESOLUTION_DEPTH: u32 = 256;

/// RAII depth guard for one resolution step.
///
/// Entering increments the thread-local depth; dropping decrements it
/// (including during unwinding), so a failed or panicking constructor never
/// leaks depth into later resolutions on the same thread.
pub(crate) struct ResolutionDepthGuard;

impl ResolutionDepthGuard {
    /// Enters one resolution step. Returns `None` when the chain already sits
    /// at [`MAX_RESOLUTION_DEPTH`]; callers map that to a cycle error instead
    /// of recursing further.
    pub(crate) fn enter() -> Option<Self> {
        RESOLUTION_DEPTH.with(|cell| {
            let depth = cell.get();
            if depth >= MAX_RESOLUTION_DEPTH {
                None
            } else {
                cell.set(depth + 1);
                Some(Self)
            }
        })
    }
}

impl Drop for ResolutionDepthGuard {
    fn drop(&mut self) {
        RESOLUTION_DEPTH.with(|cell| cell.set(cell.get().saturating_sub(1)));
    }
}

/// Scope of the resolution chain running on this thread.
///
/// The outermost resolution creates the attempt; nested resolutions reuse it.
/// Dropping the outermost scope (normally or while unwinding) clears the
/// thread-local identity and releases the attempt's leftover edges.
pub(crate) struct AttemptScope {
    _attempt: Option<Attempt>,
}

impl AttemptScope {
    pub(crate) fn enter(coordinator: &Coordinator) -> Self {
        let attempt = CURRENT_ATTEMPT.with(|cell| {
            let mut cell = cell.borrow_mut();
            if !cell.is_empty() {
                None
            } else {
                let attempt = coordinator.attempt();
                cell.push(attempt.identity());
                Some(attempt)
            }
        });
        Self { _attempt: attempt }
    }
}

impl Drop for AttemptScope {
    fn drop(&mut self) {
        if self._attempt.is_some() {
            CURRENT_ATTEMPT.with(|cell| {
                let _ = cell.borrow_mut().pop();
            });
        }
    }
}

/// Poll-scoped installation of one resolution chain's identity.
///
/// Asynchronous resolution futures may be polled on any thread and may move
/// between polls, so the chain identity lives in the future and is installed
/// into the thread-local scope for the duration of each poll. Nested polls
/// keep the enclosing identity (the chain-reuse rule); dropping the guard
/// restores whatever was there before, which is nothing at the outermost
/// poll of the chain.
pub(crate) struct InstalledAttempt {
    installed: bool,
}

impl InstalledAttempt {
    pub(crate) fn install(identity: &AttemptIdentity) -> Self {
        let installed = CURRENT_ATTEMPT.with(|cell| {
            let mut cell = cell.borrow_mut();
            let top = cell.last();
            if top.is_some_and(|ambient| ambient.is_same(identity)) {
                false
            } else {
                cell.push(identity.clone());
                true
            }
        });
        Self { installed }
    }
}

impl Drop for InstalledAttempt {
    fn drop(&mut self) {
        if self.installed {
            CURRENT_ATTEMPT.with(|cell| {
                let _ = cell.borrow_mut().pop();
            });
        }
    }
}

/// Identity of the resolution chain running on this thread, if any: the
/// innermost ambient identity (the top of the ancestry stack).
pub(crate) fn current_attempt() -> Option<AttemptIdentity> {
    CURRENT_ATTEMPT.with(|cell| cell.borrow().last().cloned())
}

thread_local! {
    /// Singleton constructors currently being polled on this thread, as
    /// `(slot, lease token)` frames. A sibling poll runs after the first
    /// child's frame popped, so only a resolution nested inside the
    /// owner's own constructor poll sees its frame: that distinguishes a
    /// recursive self-wait (cycle) from a sibling branch (wait).
    static CONSTRUCTOR_STACK: RefCell<Vec<(usize, u64)>> = const { RefCell::new(Vec::new()) };
}

/// Frame marking one constructor poll on this thread; popped on drop,
/// including during unwinding.
pub(crate) struct ConstructorFrame;

pub(crate) fn enter_constructor(slot: usize, token: u64) -> ConstructorFrame {
    CONSTRUCTOR_STACK.with(|cell| cell.borrow_mut().push((slot, token)));
    ConstructorFrame
}

impl Drop for ConstructorFrame {
    fn drop(&mut self) {
        CONSTRUCTOR_STACK.with(|cell| {
            let _ = cell.borrow_mut().pop();
        });
    }
}

/// Whether `(slot, token)` is on this thread's constructor stack.
pub(crate) fn in_constructor(slot: usize, token: u64) -> bool {
    CONSTRUCTOR_STACK.with(|cell| cell.borrow().contains(&(slot, token)))
}

/// Keys along a path from `start` to `target`, following wait edges.
fn cycle_path(state: &State, start: u64, target: u64) -> Option<Vec<&'static str>> {
    let mut stack = vec![(start, Vec::new())];
    let mut visited = HashSet::new();
    while let Some((current, path)) = stack.pop() {
        if current == target {
            return Some(path);
        }
        if !visited.insert(current) {
            continue;
        }
        for (edge_id, (from, to, key, _)) in &state.edges {
            if *from == current && !state.inactive_edges.contains(edge_id) {
                let mut next = path.clone();
                next.push(key);
                stack.push((*to, next));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;

    use super::{Coordinator, LeaseKey, WaitError};

    #[test]
    fn direct_cycle_is_rejected_without_residue() {
        let c = Coordinator::new();
        let a = c.attempt();
        let b = c.attempt();
        let edge = c
            .wait_for(
                &a.identity(),
                &b.identity(),
                "svc",
                LeaseKey { slot: 0, token: 0 },
            )
            .unwrap();
        assert_eq!(c.wait_edge_count(), 1);
        let res = c.wait_for(
            &b.identity(),
            &a.identity(),
            "svc",
            LeaseKey { slot: 0, token: 0 },
        );
        assert!(matches!(res, Err(WaitError::Cycle { .. })));
        assert_eq!(c.wait_edge_count(), 1);
        drop(edge);
        assert_eq!(c.wait_edge_count(), 0);
        // A successful retry follows the cleanup.
        let a2 = c.attempt();
        let b2 = c.attempt();
        let e = c
            .wait_for(
                &a2.identity(),
                &b2.identity(),
                "svc",
                LeaseKey { slot: 0, token: 0 },
            )
            .unwrap();
        drop(e);
        assert_eq!(c.wait_edge_count(), 0);
    }

    #[test]
    fn transitive_cycle_is_rejected() {
        let c = Coordinator::new();
        let a = c.attempt();
        let b = c.attempt();
        let cc = c.attempt();
        let e1 = c
            .wait_for(
                &a.identity(),
                &b.identity(),
                "x",
                LeaseKey { slot: 0, token: 0 },
            )
            .unwrap();
        let e2 = c
            .wait_for(
                &b.identity(),
                &cc.identity(),
                "y",
                LeaseKey { slot: 0, token: 0 },
            )
            .unwrap();
        let res = c.wait_for(
            &cc.identity(),
            &a.identity(),
            "z",
            LeaseKey { slot: 0, token: 0 },
        );
        assert!(matches!(res, Err(WaitError::Cycle { .. })));
        drop(e2);
        drop(e1);
        assert_eq!(c.wait_edge_count(), 0);
    }

    #[test]
    fn cross_attempt_cleanup_and_retry() {
        let c = Coordinator::new();
        let owner = c.attempt();
        let waiter = c.attempt();
        let edge = c
            .wait_for(
                &waiter.identity(),
                &owner.identity(),
                "svc",
                LeaseKey { slot: 0, token: 0 },
            )
            .unwrap();
        assert_eq!(c.wait_edge_count(), 1);
        // Dropping the waiter attempt cleans its edges.
        drop(waiter);
        assert_eq!(c.wait_edge_count(), 0);
        // The owner remains usable.
        let _ = c.wait_edge_count();
        drop(edge);
        // The retry succeeds.
        let a = c.attempt();
        let b = c.attempt();
        let e = c
            .wait_for(
                &a.identity(),
                &b.identity(),
                "svc",
                LeaseKey { slot: 0, token: 0 },
            )
            .unwrap();
        drop(e);
        assert_eq!(c.wait_edge_count(), 0);
    }

    #[test]
    fn drop_does_not_erase_wrong_edge() {
        let c = Coordinator::new();
        let a = c.attempt();
        let b = c.attempt();
        let c2 = c.attempt();
        let e1 = c
            .wait_for(
                &a.identity(),
                &b.identity(),
                "one",
                LeaseKey { slot: 0, token: 0 },
            )
            .unwrap();
        let e2 = c
            .wait_for(
                &b.identity(),
                &c2.identity(),
                "two",
                LeaseKey { slot: 0, token: 0 },
            )
            .unwrap();
        assert_eq!(c.wait_edge_count(), 2);
        drop(e1);
        assert_eq!(c.wait_edge_count(), 1);
        // The e2 edge remains.
        drop(e2);
        assert_eq!(c.wait_edge_count(), 0);
    }

    #[test]
    fn two_owner_deterministic_cycle() {
        use std::sync::{Arc, Barrier};
        use std::time::{Duration, Instant};

        let c = Coordinator::new();
        let a = Arc::new(c.attempt());
        let b = Arc::new(c.attempt());
        let (a2, b2) = (Arc::clone(&a), Arc::clone(&b));
        let (c1, c2) = (c.clone(), c.clone());
        let entered = Arc::new(Barrier::new(2));
        let entered2 = Arc::clone(&entered);
        let (ready_tx, ready_rx) = mpsc::channel();
        let (checked_tx, checked_rx) = mpsc::channel();
        let (finished_tx, finished_rx) = mpsc::channel();
        let finished2 = finished_tx.clone();
        let deadline = Instant::now() + Duration::from_secs(5);

        let first = thread::spawn(move || {
            entered.wait();
            let edge = c1
                .wait_for(
                    &a.identity(),
                    &b.identity(),
                    "svc",
                    LeaseKey { slot: 0, token: 0 },
                )
                .expect("first edge");
            ready_tx.send(()).unwrap();
            checked_rx.recv().expect("reciprocal edge was checked");
            drop(edge);
            assert_eq!(c1.wait_edge_count(), 0);
            let retry = c1
                .wait_for(
                    &b.identity(),
                    &a.identity(),
                    "svc",
                    LeaseKey { slot: 0, token: 0 },
                )
                .expect("retry after cleanup");
            drop(retry);
            assert_eq!(c1.wait_edge_count(), 0);
            drop((a, b));
            finished_tx.send(()).unwrap();
        });

        let second = thread::spawn(move || {
            entered2.wait();
            ready_rx.recv().expect("first edge is live");
            assert!(matches!(
                c2.wait_for(
                    &b2.identity(),
                    &a2.identity(),
                    "svc",
                    LeaseKey { slot: 0, token: 0 }
                ),
                Err(WaitError::Cycle { .. })
            ));
            assert_eq!(c2.wait_edge_count(), 1);
            drop((a2, b2));
            checked_tx.send(()).unwrap();
            finished2.send(()).unwrap();
        });

        // On regression, fail without joining a worker that might never return.
        for _ in 0..2 {
            finished_rx
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("both cycle workers must finish");
        }
        first.join().unwrap();
        second.join().unwrap();
    }

    #[test]
    fn foreign_attempts_are_rejected() {
        let c1 = Coordinator::new();
        let c2 = Coordinator::new();
        let a = c1.attempt();
        let b = c2.attempt();
        assert!(matches!(
            c1.wait_for(
                &a.identity(),
                &b.identity(),
                "svc",
                LeaseKey { slot: 0, token: 0 }
            ),
            Err(WaitError::Foreign)
        ));
        assert_eq!(c1.wait_edge_count(), 0);
        assert!(matches!(
            c2.wait_for(
                &b.identity(),
                &a.identity(),
                "svc",
                LeaseKey { slot: 0, token: 0 }
            ),
            Err(WaitError::Foreign)
        ));
        assert_eq!(c2.wait_edge_count(), 0);
    }

    #[test]
    fn panic_unwind_cleans_edge() {
        let c = Coordinator::new();
        let a = std::sync::Arc::new(c.attempt());
        let b = std::sync::Arc::new(c.attempt());
        let c2 = c.clone();
        let a2 = std::sync::Arc::clone(&a);
        let b2 = std::sync::Arc::clone(&b);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _edge = c2
                .wait_for(
                    &a2.identity(),
                    &b2.identity(),
                    "svc",
                    LeaseKey { slot: 0, token: 0 },
                )
                .unwrap();
            panic!("boom");
        }));
        assert!(result.is_err());
        assert_eq!(c.wait_edge_count(), 0);
    }

    #[test]
    fn dropping_one_arc_clone_keeps_edge_until_true_owner_drops() {
        use std::sync::Arc;
        let c = Coordinator::new();
        let owner = Arc::new(c.attempt());
        let waiter = Arc::new(c.attempt());
        let edge_waiter = Arc::clone(&waiter);
        let edge = c
            .wait_for(
                &edge_waiter.identity(),
                &owner.identity(),
                "svc",
                LeaseKey { slot: 0, token: 0 },
            )
            .unwrap();
        assert_eq!(c.wait_edge_count(), 1);
        drop(edge_waiter);
        assert_eq!(c.wait_edge_count(), 1);
        drop(edge);
        assert_eq!(c.wait_edge_count(), 0);
        drop(waiter);
        drop(owner);
    }

    #[test]
    fn cycle_error_reports_the_waited_service_path() {
        let c = Coordinator::new();
        let a = c.attempt();
        let b = c.attempt();
        let _edge = c
            .wait_for(
                &a.identity(),
                &b.identity(),
                "b",
                LeaseKey { slot: 0, token: 0 },
            )
            .unwrap();
        let err = match c.wait_for(
            &b.identity(),
            &a.identity(),
            "a",
            LeaseKey { slot: 0, token: 0 },
        ) {
            Err(error) => error,
            Ok(_) => panic!("a cycle must be rejected"),
        };
        assert_eq!(
            err,
            WaitError::Cycle {
                path: vec!["a", "b", "a"]
            }
        );
        // A rejected wait leaves no residue: only the first edge remains.
        assert_eq!(c.wait_edge_count(), 1);
    }

    #[test]
    fn attempt_scope_is_reused_by_nested_resolution_and_cleared_after() {
        use super::{AttemptScope, current_attempt};

        let c = Coordinator::new();
        assert!(current_attempt().is_none());
        {
            let _outer = AttemptScope::enter(&c);
            let outer = current_attempt().expect("outer attempt");
            {
                let _inner = AttemptScope::enter(&c);
                let inner = current_attempt().expect("nested resolution reuses it");
                assert_eq!(inner.id, outer.id);
            }
            assert!(
                current_attempt().is_some(),
                "dropping a nested scope keeps the enclosing attempt"
            );
        }
        assert!(
            current_attempt().is_none(),
            "dropping the outermost scope clears the thread identity"
        );
    }

    #[test]
    fn attempt_scope_clears_the_thread_identity_while_unwinding() {
        use super::{AttemptScope, current_attempt};

        let c = Coordinator::new();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _scope = AttemptScope::enter(&c);
            assert!(current_attempt().is_some());
            panic!("boom");
        }));
        assert!(result.is_err());
        assert!(current_attempt().is_none());
    }

    #[test]
    fn attempt_and_edge_ids_start_at_one_and_increment() {
        use super::LeaseKey;

        let c = Coordinator::new();
        let first = c.attempt();
        let second = c.attempt();
        assert_eq!(first.id, 1);
        assert_eq!(second.id, 2);

        let edge = c
            .wait_for(
                &first.identity(),
                &second.identity(),
                "svc",
                LeaseKey { slot: 0, token: 0 },
            )
            .unwrap();
        assert_eq!(edge.edge_id, 1);
        drop(edge);

        let third = c.attempt();
        let edge = c
            .wait_for(
                &second.identity(),
                &third.identity(),
                "svc",
                LeaseKey { slot: 0, token: 0 },
            )
            .unwrap();
        assert_eq!(third.id, 3);
        assert_eq!(edge.edge_id, 2);
    }

    #[test]
    fn resolution_depth_guard_drop_restores_capacity() {
        use super::{MAX_RESOLUTION_DEPTH, ResolutionDepthGuard};

        drop(ResolutionDepthGuard::enter().expect("first guard"));
        let mut guards = Vec::new();
        for _ in 0..MAX_RESOLUTION_DEPTH {
            guards.push(ResolutionDepthGuard::enter());
        }
        assert!(
            guards.iter().all(Option::is_some),
            "a dropped guard must restore the full depth budget"
        );
    }
}
