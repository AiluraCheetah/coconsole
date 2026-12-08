//! Singleton constructor failure and retry (issue #144 / 04.15).
//!
//! Proves SPEC-12 failure recovery on the typed path: a failed first attempt
//! is observable with its source error, releases only that attempt's
//! initialization state, and lets blocked waiters and later resolutions
//! publish exactly one shared success. A registered optional singleton whose
//! constructor fails is an error, never `None`.
//!
//! The gate rendezvous is deterministic: the first constructor attempt blocks
//! until every competing caller has announced its resolution, then the attempt
//! count pins exactly how many constructor runs happened. No sleeps and no
//! timing assumptions. Each concurrent scenario runs under a bounded watchdog,
//! so a hypothetical deadlock fails the test explicitly instead of hanging it.
//!
//! Coverage boundary: announcing a resolution is not the same as being parked
//! on the singleton slot's condition variable. A caller that arrives after the
//! failed owner released the slot simply makes its own attempt, so a schedule
//! where nobody was parked could still pass if the failure wakeup regressed.
//! When a caller is parked, the watchdog turns a missing wakeup into an
//! explicit failure instead of a hang. Forcing the parked state would need
//! waiter bookkeeping inside the private slot, which an integration test
//! cannot observe without a new test-only public API, and a chosen wakeup
//! policy is open per SPEC-12/POC-02; 04.15 therefore documents the boundary
//! instead of adding test-only production state.

use std::any::Any;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use coconsole_container::{
    ConstructorMode, ErasedInvokeError, FrozenServices, ResolveError, ServiceDescriptor,
    ServiceIdentity, ServiceLifetime, Services,
};

static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static BUILDS: AtomicUsize = AtomicUsize::new(0);
static FAIL_BUDGET: AtomicUsize = AtomicUsize::new(0);
static PANIC_ONCE: AtomicBool = AtomicBool::new(false);
static ARM_GATE: AtomicBool = AtomicBool::new(false);

#[derive(Debug, PartialEq)]
struct RetryCache(usize);

type BuildResult = Result<RetryCache, &'static str>;

/// Deterministic owner/waiter rendezvous (same protocol as the erased
/// recovery tests): attempt 1 blocks until the test releases it, so the
/// competing callers are queued on the singleton slot while it runs.
struct Gate {
    state: std::sync::Mutex<GateState>,
    changed: std::sync::Condvar,
}

#[derive(Clone, Copy)]
struct GateState {
    owner_blocked: bool,
    waiters_ready: usize,
    released: bool,
}

impl Gate {
    const fn new() -> Self {
        Self {
            state: std::sync::Mutex::new(GateState {
                owner_blocked: false,
                waiters_ready: 0,
                released: false,
            }),
            changed: std::sync::Condvar::new(),
        }
    }

    fn reset(&self) {
        *self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = GateState {
            owner_blocked: false,
            waiters_ready: 0,
            released: false,
        };
    }

    fn owner_block(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.owner_blocked = true;
        self.changed.notify_all();
        while !state.released {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    fn wait_owner_blocked(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        while !state.owner_blocked {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    fn waiter_ready(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.waiters_ready += 1;
        self.changed.notify_all();
    }

    fn wait_waiters_ready(&self, count: usize) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        while state.waiters_ready < count {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    fn release(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.released = true;
        self.changed.notify_all();
    }
}

static GATE: Gate = Gate::new();

/// Upper bound for one concurrent scenario.
///
/// The rendezvous completes in microseconds, so the bound never fires on a
/// healthy run; it only turns a hypothetical deadlock into an explicit test
/// failure. On expiry the scenario thread is detached: it owns everything it
/// touches, so the panic is sound and the process can still exit.
const SCENARIO_BOUND: Duration = Duration::from_secs(10);

fn run_bounded<R: Send + 'static>(scenario: impl FnOnce() -> R + Send + 'static) -> R {
    let (sender, receiver) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        let _ = sender.send(scenario());
    });
    match receiver.recv_timeout(SCENARIO_BOUND) {
        Ok(value) => {
            handle.join().expect("scenario thread finished");
            value
        }
        Err(_) => panic!(
            "concurrent scenario did not finish within {SCENARIO_BOUND:?}: \
             an owner or waiter is stuck (possible deadlock)"
        ),
    }
}

fn build_retry_cache() -> BuildResult {
    let attempt = BUILDS.fetch_add(1, Ordering::SeqCst) + 1;
    if attempt == 1 && ARM_GATE.load(Ordering::SeqCst) {
        GATE.owner_block();
    }
    if attempt == 1 && PANIC_ONCE.swap(false, Ordering::SeqCst) {
        panic!("first-panics");
    }
    if attempt <= FAIL_BUDGET.load(Ordering::SeqCst) {
        Err("boom")
    } else {
        Ok(RetryCache(attempt))
    }
}

fn erase_retry(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    match build_retry_cache() {
        Ok(value) => Ok(Box::new(value)),
        Err(message) => Err(ErasedInvokeError::Constructor(Box::new(message.to_owned()))),
    }
}

fn reset(fail_budget: usize) {
    BUILDS.store(0, Ordering::SeqCst);
    FAIL_BUDGET.store(fail_budget, Ordering::SeqCst);
    PANIC_ONCE.store(false, Ordering::SeqCst);
    ARM_GATE.store(false, Ordering::SeqCst);
    GATE.reset();
}

const RETRY_ID: ServiceIdentity<RetryCache> = ServiceIdentity::new("retry_cache");

fn registry() -> FrozenServices {
    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                RETRY_ID,
                ServiceLifetime::Singleton,
                ConstructorMode::Sync,
                &[],
                build_retry_cache as fn() -> BuildResult,
            )
            .with_erased_invoker(erase_retry),
        )
        .unwrap();
    services.freeze()
}

type ResolveResult = Result<Arc<RetryCache>, ResolveError<&'static str>>;

fn resolve_in(registry: &coconsole_container::FrozenServices) -> ResolveResult {
    registry.resolve_singleton::<RetryCache, fn() -> BuildResult>(RETRY_ID)
}

#[test]
fn first_failure_is_observable_and_blocked_waiters_publish_one_shared_success() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    reset(1);
    ARM_GATE.store(true, Ordering::SeqCst);

    let (results, later, builds) = run_bounded(|| {
        let registry = registry();
        let results: Vec<ResolveResult> = std::thread::scope(|scope| {
            let owner = scope.spawn(|| resolve_in(&registry));
            GATE.wait_owner_blocked();
            let waiters: Vec<_> = (0..3)
                .map(|_| {
                    scope.spawn(|| {
                        GATE.waiter_ready();
                        resolve_in(&registry)
                    })
                })
                .collect();
            GATE.wait_waiters_ready(3);
            GATE.release();
            let mut all = vec![owner.join().unwrap()];
            all.extend(waiters.into_iter().map(|w| w.join().unwrap()));
            all
        });
        // A stale owner would block this request forever; the watchdog bounds it.
        let later = resolve_in(&registry);
        (results, later, BUILDS.load(Ordering::SeqCst))
    });

    // Attempt 1 failed and was reported to its caller with the source error;
    // exactly one waiter then published the shared success (attempt 2).
    assert_eq!(
        results[0],
        Err(ResolveError::Constructor("boom")),
        "owner keeps the source error: {:?}",
        results[0].as_ref().map(|arc| arc.0)
    );
    assert_eq!(builds, 2);
    let shared: Vec<&Arc<RetryCache>> = results.iter().filter_map(|r| r.as_ref().ok()).collect();
    assert_eq!(
        shared.len(),
        3,
        "every blocked waiter recovered: {results:?}"
    );
    assert!(shared.iter().all(|arc| Arc::ptr_eq(arc, shared[0])));
    assert_eq!(shared[0].0, 2);

    // No stale owner or cached failure remains: the later resolution returned
    // the same instance without running the constructor again.
    let later = later.expect("later resolution succeeds");
    assert!(Arc::ptr_eq(&later, shared[0]));
}

#[test]
fn concurrent_callers_each_observe_the_source_error_once_before_later_success() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    reset(usize::MAX);
    ARM_GATE.store(true, Ordering::SeqCst);

    let (results, published, again, builds) = run_bounded(|| {
        let registry = registry();
        let results: Vec<ResolveResult> = std::thread::scope(|scope| {
            let owner = scope.spawn(|| resolve_in(&registry));
            GATE.wait_owner_blocked();
            let waiters: Vec<_> = (0..2)
                .map(|_| {
                    scope.spawn(|| {
                        GATE.waiter_ready();
                        resolve_in(&registry)
                    })
                })
                .collect();
            GATE.wait_waiters_ready(2);
            GATE.release();
            let mut all = vec![owner.join().unwrap()];
            all.extend(waiters.into_iter().map(|w| w.join().unwrap()));
            all
        });
        // A cached failure or stale owner would poison these requests; the
        // watchdog bounds the possibility of a hang.
        FAIL_BUDGET.store(0, Ordering::SeqCst);
        let published = resolve_in(&registry);
        let again = resolve_in(&registry);
        (results, published, again, BUILDS.load(Ordering::SeqCst))
    });

    // No waiter hangs and no failure is cached or hidden: each of the three
    // callers made exactly one attempt and observed the source error.
    assert_eq!(results.len(), 3);
    assert!(
        results
            .iter()
            .all(|r| *r == Err(ResolveError::Constructor("boom"))),
        "{results:?}"
    );

    // A later request is a fresh attempt and publishes one shared success.
    let published = published.expect("later request publishes");
    assert_eq!(published.0, 4);
    let again = again.expect("success is shared");
    assert!(Arc::ptr_eq(&published, &again));
    assert_eq!(builds, 4);
}

#[test]
fn panicking_attempt_releases_the_slot_for_a_blocked_waiter() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    reset(0);
    PANIC_ONCE.store(true, Ordering::SeqCst);
    ARM_GATE.store(true, Ordering::SeqCst);

    let (owner_panicked, recovered, later, builds) = run_bounded(|| {
        let registry = registry();
        let (owner_panicked, recovered) = std::thread::scope(|scope| {
            let owner = scope.spawn(|| resolve_in(&registry));
            GATE.wait_owner_blocked();
            let waiter = scope.spawn(|| {
                GATE.waiter_ready();
                resolve_in(&registry)
            });
            GATE.wait_waiters_ready(1);
            GATE.release();
            (
                owner.join().is_err(),
                waiter.join().unwrap().expect("waiter recovers after panic"),
            )
        });
        let later = resolve_in(&registry);
        (
            owner_panicked,
            recovered,
            later,
            BUILDS.load(Ordering::SeqCst),
        )
    });

    assert!(owner_panicked, "the panicking caller sees the panic");
    assert_eq!(builds, 2);
    assert_eq!(recovered.0, 2);

    // The panic left no stale owner behind.
    let later = later.expect("later resolution succeeds");
    assert!(Arc::ptr_eq(&later, &recovered));
}

#[test]
fn optional_registered_failure_is_an_error_not_none_and_recovers() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    reset(1);

    let registry = registry();

    // Registered key, failing constructor: an error, never `None`.
    let err = registry
        .resolve_optional_singleton::<RetryCache, fn() -> BuildResult>(RETRY_ID)
        .expect_err("registered failure must propagate");
    assert_eq!(err, ResolveError::Constructor("boom"));

    // Absence is still the only `None`.
    let absent: ServiceIdentity<RetryCache> = ServiceIdentity::new("absent_cache");
    let none = registry
        .resolve_optional_singleton::<RetryCache, fn() -> BuildResult>(absent)
        .unwrap();
    assert!(none.is_none());

    // The released attempt lets the next request publish the shared success.
    let recovered = registry
        .resolve_optional_singleton::<RetryCache, fn() -> BuildResult>(RETRY_ID)
        .expect("optional recovery succeeds")
        .expect("registered key resolves to Some");
    assert_eq!(recovered.0, 2);
    assert_eq!(BUILDS.load(Ordering::SeqCst), 2);
}

#[test]
fn optional_waiter_recovers_after_owner_failure() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    reset(1);
    ARM_GATE.store(true, Ordering::SeqCst);

    type OptionalResult = Result<Option<Arc<RetryCache>>, ResolveError<&'static str>>;
    let (results, later, builds) = run_bounded(|| {
        let registry = registry();
        let results: Vec<OptionalResult> = std::thread::scope(|scope| {
            let owner = scope.spawn(|| {
                registry.resolve_optional_singleton::<RetryCache, fn() -> BuildResult>(RETRY_ID)
            });
            GATE.wait_owner_blocked();
            let waiter = scope.spawn(|| {
                GATE.waiter_ready();
                registry.resolve_optional_singleton::<RetryCache, fn() -> BuildResult>(RETRY_ID)
            });
            GATE.wait_waiters_ready(1);
            GATE.release();
            vec![owner.join().unwrap(), waiter.join().unwrap()]
        });
        let later = resolve_in(&registry);
        (results, later, BUILDS.load(Ordering::SeqCst))
    });

    assert_eq!(results[0], Err(ResolveError::Constructor("boom")));
    let recovered = results[1].as_ref().expect("waiter optional resolves");
    assert!(recovered.is_some(), "waiter recovers to Some, not None");
    assert_eq!(builds, 2);
    let later = later.expect("later resolution succeeds");
    assert!(Arc::ptr_eq(&later, recovered.as_ref().unwrap()));
}

#[test]
fn optional_erased_registered_failure_is_an_error_not_none_and_recovers() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    reset(1);

    let registry = registry();

    // Registered key, failing erased constructor: an error carrying the source
    // message, never `None`.
    let failure = registry.resolve_optional_singleton_erased::<RetryCache>(RETRY_ID);
    assert!(
        matches!(&failure, Err(ResolveError::Constructor(error)) if format!("{error}") == "boom"),
        "{failure:?}"
    );

    // Absence is still the only `None` on the erased path.
    let absent: ServiceIdentity<RetryCache> = ServiceIdentity::new("absent_cache");
    assert!(
        registry
            .resolve_optional_singleton_erased::<RetryCache>(absent)
            .unwrap()
            .is_none()
    );

    // The released attempt lets the next erased request publish the success.
    let recovered = registry
        .resolve_optional_singleton_erased::<RetryCache>(RETRY_ID)
        .expect("erased optional recovery succeeds")
        .expect("registered key resolves to Some");
    assert_eq!(recovered.0, 2);
    assert_eq!(BUILDS.load(Ordering::SeqCst), 2);
}
