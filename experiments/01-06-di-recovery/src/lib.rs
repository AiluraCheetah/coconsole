//! Bounded, synchronous model of singleton contention; not a production scheduler.

#![cfg(test)]
use std::{
    collections::HashMap,
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

#[derive(Debug, PartialEq, Eq)]
enum Error {
    Cycle,
    TimedOut,
    Failed,
    Cancelled,
}

type Attempt = u64;
type Key = &'static str;

enum Slot {
    Initializing(Attempt),
    Ready(Arc<u8>),
}

#[derive(Default)]
struct State {
    slots: HashMap<Key, Slot>,
    waits_for: HashMap<Attempt, (Key, Attempt)>,
}

#[derive(Default)]
struct Container {
    state: Mutex<State>,
    changed: Condvar,
}

/// Abandoning the owner removes only its own pending slot and wakes waiters.
struct Initialization<'a> {
    container: &'a Container,
    key: Key,
    owner: Attempt,
}

impl Drop for Initialization<'_> {
    fn drop(&mut self) {
        let mut state = self.container.state.lock().unwrap();
        if matches!(state.slots.get(self.key), Some(Slot::Initializing(owner)) if *owner == self.owner)
        {
            state.slots.remove(self.key);
            // That key no longer has an owner; these waits cannot participate in new cycles.
            state
                .waits_for
                .retain(|_, edge| *edge != (self.key, self.owner));
            self.container.changed.notify_all();
        }
    }
}

impl Container {
    // Each attempt is unique among live resolution chains, and may have one
    // outbound synchronous wait. Nested resolution retains the same identity.
    fn get(
        &self,
        key: Key,
        attempt: Attempt,
        init: impl FnOnce() -> Result<u8, Error>,
    ) -> Result<Arc<u8>, Error> {
        self.get_with_timeout(key, attempt, Duration::from_secs(3), init)
    }

    fn get_with_timeout(
        &self,
        key: Key,
        attempt: Attempt,
        timeout: Duration,
        init: impl FnOnce() -> Result<u8, Error>,
    ) -> Result<Arc<u8>, Error> {
        let deadline = Instant::now() + timeout;
        loop {
            let mut state = self.state.lock().unwrap();
            match state.slots.get(key) {
                Some(Slot::Ready(value)) => return Ok(Arc::clone(value)),
                Some(Slot::Initializing(owner)) => {
                    // Local recursion is the owner==attempt case of the same walk.
                    let owner = *owner;
                    let mut current = owner;
                    loop {
                        if current == attempt {
                            return Err(Error::Cycle);
                        }
                        match state.waits_for.get(&current) {
                            Some(&(_, next)) => current = next,
                            None => break,
                        }
                    }
                    let wait = deadline.saturating_duration_since(Instant::now());
                    if wait.is_zero() {
                        return Err(Error::TimedOut);
                    }
                    assert!(state.waits_for.insert(attempt, (key, owner)).is_none());
                    let (mut state, _) = self.changed.wait_timeout(state, wait).unwrap();
                    state.waits_for.remove(&attempt);
                }
                None => {
                    state.slots.insert(key, Slot::Initializing(attempt));
                    drop(state);
                    let _initialization = Initialization {
                        container: self,
                        key,
                        owner: attempt,
                    };
                    // Never run user-provided constructors while the graph is locked.
                    let result = Arc::new(init()?);
                    let mut state = self.state.lock().unwrap();
                    state.slots.insert(key, Slot::Ready(Arc::clone(&result)));
                    state.waits_for.retain(|_, edge| *edge != (key, attempt));
                    drop(state);
                    self.changed.notify_all();
                    return Ok(result);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{
            Barrier,
            atomic::{AtomicBool, AtomicUsize, Ordering},
            mpsc,
        },
        thread,
    };

    #[test]
    fn direct_and_indirect_cycles_abort_then_restart() {
        let c = Container::default();
        assert_eq!(
            c.get("a", 1, || c.get("a", 1, || Ok(0)).map(|x| *x)),
            Err(Error::Cycle)
        );
        let indirect = c.get("a", 1, || {
            c.get("b", 1, || c.get("a", 1, || Ok(0)).map(|x| *x))
                .map(|x| *x)
        });
        assert_eq!(indirect, Err(Error::Cycle));
        assert_eq!(c.get("a", 2, || Ok(3)), Ok(Arc::new(3)));
        assert_eq!(c.get("b", 2, || Ok(4)), Ok(Arc::new(4)));
    }

    #[test]
    fn cross_task_cycle_detected_without_waiting_for_timeout() {
        let c = Container::default();
        let entered = Barrier::new(2);
        let (done, result) = mpsc::channel();
        thread::scope(|s| {
            for (identity, first, second) in [(1, "a", "b"), (2, "b", "a")] {
                let c = &c;
                let entered = &entered;
                let done = done.clone();
                s.spawn(move || {
                    let output = c.get(first, identity, || {
                        entered.wait();
                        c.get(second, identity, || Err(Error::Failed)).map(|x| *x)
                    });
                    done.send(output).unwrap();
                });
            }
            let first = result.recv_timeout(Duration::from_secs(4)).unwrap();
            let second = result.recv_timeout(Duration::from_secs(4)).unwrap();
            assert!([&first, &second].contains(&&Err(Error::Cycle)));
            assert!([&first, &second].contains(&&Err(Error::Failed)));
        });
        assert_eq!(c.get("a", 3, || Ok(7)), Ok(Arc::new(7)));
        assert!(c.state.lock().unwrap().waits_for.is_empty());
    }

    #[test]
    fn eight_requests_publish_once_and_share_identity() {
        let c = Container::default();
        let attempted = AtomicUsize::new(0);
        let start = Barrier::new(8);
        let (ready, results) = mpsc::channel();
        thread::scope(|s| {
            for id in 0..8 {
                let (c, start, attempted, ready) = (&c, &start, &attempted, ready.clone());
                s.spawn(move || {
                    start.wait();
                    let value = c
                        .get("x", id, || {
                            attempted.fetch_add(1, Ordering::Relaxed);
                            Ok(5)
                        })
                        .unwrap();
                    ready.send(value).unwrap();
                });
            }
            let first = results.recv_timeout(Duration::from_secs(4)).unwrap();
            for _ in 1..8 {
                assert!(Arc::ptr_eq(
                    &first,
                    &results.recv_timeout(Duration::from_secs(4)).unwrap()
                ));
            }
        });
        assert_eq!(attempted.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn failure_and_cooperative_cancellation_allow_retry() {
        let c = Container::default();
        assert_eq!(c.get("x", 1, || Err(Error::Failed)), Err(Error::Failed));
        let stop = AtomicBool::new(false);
        let (entered, owner_entered) = mpsc::channel();
        let (release, released) = mpsc::channel();
        thread::scope(|s| {
            let stop_ref = &stop;
            let c = &c;
            let owner = s.spawn(move || {
                c.get("x", 1, move || {
                    entered.send(()).unwrap();
                    released.recv_timeout(Duration::from_secs(3)).unwrap();
                    if stop_ref.load(Ordering::Relaxed) {
                        Err(Error::Cancelled)
                    } else {
                        Ok(8)
                    }
                })
            });
            owner_entered.recv_timeout(Duration::from_secs(3)).unwrap();
            // Simulate a deterministic cancellation at the constructor's next safe point.
            stop.store(true, Ordering::Relaxed);
            release.send(()).unwrap();
            assert_eq!(owner.join().unwrap(), Err(Error::Cancelled));
        });
        let fresh = c.get("x", 2, || Ok(9)).unwrap();
        assert!(Arc::ptr_eq(
            &fresh,
            &c.get("x", 3, || panic!("already ready")).unwrap()
        ));
    }

    #[test]
    fn timed_out_waiter_removes_its_wait_edge_without_removing_owner() {
        let c = Container::default();
        let (entered, owner_entered) = mpsc::channel();
        let (release, released) = mpsc::channel();
        thread::scope(|s| {
            let owner = s.spawn(|| {
                c.get("x", 1, move || {
                    entered.send(()).unwrap();
                    released.recv_timeout(Duration::from_secs(3)).unwrap();
                    Ok(8)
                })
            });
            owner_entered.recv_timeout(Duration::from_secs(3)).unwrap();
            assert_eq!(
                c.get_with_timeout("x", 2, Duration::from_millis(30), || Ok(0)),
                Err(Error::TimedOut)
            );
            assert!(c.state.lock().unwrap().waits_for.is_empty());
            release.send(()).unwrap();
            assert_eq!(owner.join().unwrap(), Ok(Arc::new(8)));
        });
    }
}
