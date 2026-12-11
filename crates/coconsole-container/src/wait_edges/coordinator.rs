//! The wait-for graph coordinator: attempts register edges between
//! leases; walking the graph turns would-be deadlocks into cycle errors.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use super::attempt::{Attempt, AttemptIdentity};
use super::edge::{LeaseKey, WaitEdge};

#[derive(Debug, PartialEq, Eq)]
/// Wait-graph registration failures.
pub(crate) enum WaitError {
    /// Inserting this wait would close a cycle; the path names each waited
    /// service in order, starting and ending with the edge's own key.
    Cycle { path: Vec<&'static str> },
    /// The attempts belong to different coordinators (nested registries), so
    /// they cannot share a wait-for graph.
    Foreign,
}

#[derive(Clone)]
pub(super) struct Shared {
    pub(super) state: Arc<Mutex<State>>,
    pub(super) next_edge: Arc<AtomicU64>,
}

pub(super) struct State {
    pub(super) edges: HashMap<u64, (u64, u64, &'static str, LeaseKey)>,
    /// Edges whose waited-on lease has ended (published or released). They
    /// stay registered until their waiter drops them, but cycle detection
    /// must skip them: the wait they described is already satisfied.
    pub(super) inactive_edges: HashSet<u64>,
}

/// Shared wait-for graph: edges, inactive edges, and id counters.
pub(crate) struct Coordinator {
    /// Graph state shared with every attempt/edge of this registry.
    shared: Shared,
    /// Next attempt id to hand out (ids start at 1).
    next_attempt: Arc<AtomicU64>,
}

impl Coordinator {
    /// Creates an empty coordinator; attempt and edge ids start at 1.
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
    pub(super) fn wait_edge_count(&self) -> usize {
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
    use crate::wait_edges::{Coordinator, LeaseKey, WaitError};
    use std::sync::mpsc;
    use std::thread;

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
        drop(waiter);
        assert_eq!(c.wait_edge_count(), 0);
        let _ = c.wait_edge_count();
        drop(edge);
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
        assert_eq!(c.wait_edge_count(), 1);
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
}
