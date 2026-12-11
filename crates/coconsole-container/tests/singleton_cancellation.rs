//! Singleton cancellation recovery.
//!
//! Covers cancellation recovery on the public synchronous boundary:
//! cooperative owner cancellation (the constructor observes the cancel at its
//! next safe point and returns its error) and an interrupted owner (a panic
//! unwinds through the attempt) both release only that attempt's lease, so
//! blocked waiters publish exactly one shared success and no later request
//! hangs on a stale owner. No synchronous code is forcefully preempted:
//! cancellation is the constructor's own `Err` at an explicit safe point, or
//! unwinding dropping the attempt.
//!
//! The gate rendezvous is deterministic (attempt 1 blocks until the test
//! releases it; attempt counts record how many constructor runs happened),
//! with a bounded watchdog: no sleeps, and a hypothetical deadlock fails
//! explicitly instead of hanging.
//!
//! Boundary: this file exercises the synchronous boundary only.
//! Asynchronous singleton constructors report a mode mismatch, so
//! asynchronous future-drop correctness is outside the boundary covered here.

use std::any::Any;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use coconsole_container::{
    ConstructorMode, ErasedInvokeError, FrozenServices, ResolveError, ServiceDescriptor,
    ServiceIdentity, ServiceLifetime, Services,
};

static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static BUILDS: AtomicUsize = AtomicUsize::new(0);
static CANCEL_OWNER: AtomicBool = AtomicBool::new(false);
static PANIC_ONCE: AtomicBool = AtomicBool::new(false);
static ARM_GATE: AtomicBool = AtomicBool::new(false);

#[derive(Debug, PartialEq)]
struct CancelCache(usize);

type BuildResult = Result<CancelCache, &'static str>;

mod common;
use common::{gate::Gate, run_bounded};

static GATE: Gate = Gate::new();

fn build_cancel_cache() -> BuildResult {
    let attempt = BUILDS.fetch_add(1, Ordering::SeqCst) + 1;
    if attempt == 1 && ARM_GATE.load(Ordering::SeqCst) {
        GATE.owner_block();
    }
    if attempt == 1 && PANIC_ONCE.swap(false, Ordering::SeqCst) {
        panic!("owner-interrupted");
    }
    // Cooperative cancellation: the constructor itself observes the cancel at
    // its next safe point and reports it as its own error. Nothing preempts
    // the running sync constructor.
    if attempt == 1 && CANCEL_OWNER.load(Ordering::SeqCst) {
        Err("cancelled")
    } else {
        Ok(CancelCache(attempt))
    }
}

fn erase_cancel_cache(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    match build_cancel_cache() {
        Ok(value) => Ok(Box::new(value)),
        Err(message) => Err(ErasedInvokeError::Constructor(Box::new(message.to_owned()))),
    }
}

fn reset() {
    BUILDS.store(0, Ordering::SeqCst);
    CANCEL_OWNER.store(false, Ordering::SeqCst);
    PANIC_ONCE.store(false, Ordering::SeqCst);
    ARM_GATE.store(false, Ordering::SeqCst);
    GATE.reset();
}

const CANCEL_ID: ServiceIdentity<CancelCache> = ServiceIdentity::new("cancel_cache");

fn registry() -> FrozenServices {
    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                CANCEL_ID,
                ServiceLifetime::Singleton,
                ConstructorMode::Sync,
                &[],
                build_cancel_cache as fn() -> BuildResult,
            )
            .with_erased_invoker(erase_cancel_cache),
        )
        .unwrap();
    services.freeze()
}

type ResolveResult = Result<Arc<CancelCache>, ResolveError<&'static str>>;

fn resolve_in(registry: &FrozenServices) -> ResolveResult {
    registry.resolve_singleton::<CancelCache, fn() -> BuildResult>(CANCEL_ID)
}

#[test]
fn cooperative_owner_cancellation_releases_the_lease_for_retry() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    reset();
    ARM_GATE.store(true, Ordering::SeqCst);

    let (results, later, builds) = run_bounded(|| {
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
            // Cancel the owner at its next safe point, then let it observe.
            CANCEL_OWNER.store(true, Ordering::SeqCst);
            GATE.release();
            let mut all = vec![owner.join().unwrap()];
            all.extend(waiters.into_iter().map(|w| w.join().unwrap()));
            all
        });
        let later = resolve_in(&registry);
        (results, later, BUILDS.load(Ordering::SeqCst))
    });

    // The cancelled owner keeps its own error; exactly one waiter then makes
    // the retry attempt and publishes the one shared success.
    assert_eq!(
        results[0],
        Err(ResolveError::Constructor("cancelled")),
        "cancelled owner keeps its error: {:?}",
        results[0].as_ref().map(|arc| arc.0)
    );
    assert_eq!(builds, 2);
    let shared: Vec<&Arc<CancelCache>> = results.iter().filter_map(|r| r.as_ref().ok()).collect();
    assert_eq!(shared.len(), 2, "every waiter recovered: {results:?}");
    assert!(shared.iter().all(|arc| Arc::ptr_eq(arc, shared[0])));
    assert_eq!(shared[0].0, 2);

    // Cancellation left no stale lease: a later request returns the published
    // instance without constructing again.
    let later = later.expect("later resolution succeeds");
    assert!(Arc::ptr_eq(&later, shared[0]));
}

#[test]
fn interrupted_owner_unwind_releases_the_lease_for_a_blocked_waiter() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    reset();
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
                waiter
                    .join()
                    .unwrap()
                    .expect("waiter recovers after interruption"),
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

    // The interrupted owner unwound (its caller sees the panic); dropping the
    // attempt released the lease, so the waiter published the success.
    assert!(owner_panicked, "the interrupted caller sees the panic");
    assert_eq!(builds, 2);
    assert_eq!(recovered.0, 2);

    let later = later.expect("later resolution succeeds");
    assert!(Arc::ptr_eq(&later, &recovered));
}

#[test]
fn erased_owner_cancellation_is_observable_and_retryable() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    reset();
    CANCEL_OWNER.store(true, Ordering::SeqCst);

    let registry = registry();

    let failure = registry.resolve_singleton_erased::<CancelCache>(CANCEL_ID);
    assert!(
        matches!(&failure, Err(ResolveError::Constructor(error)) if format!("{error}") == "cancelled"),
        "{failure:?}"
    );

    // The cancelled erased attempt left no stale lease: clearing the cancel
    // lets the next erased request publish, shared with the typed path.
    CANCEL_OWNER.store(false, Ordering::SeqCst);
    let published = registry
        .resolve_singleton_erased::<CancelCache>(CANCEL_ID)
        .expect("erased retry publishes");
    assert_eq!(published.0, 2);
    let typed = resolve_in(&registry).expect("typed path shares the erased success");
    assert!(Arc::ptr_eq(&published, &typed));
    assert_eq!(BUILDS.load(Ordering::SeqCst), 2);
}
