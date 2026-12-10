//! Runtime wait-edge cycle protocol.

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
