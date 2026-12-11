//! Concurrent singleton initialization and cross-task cycle coordination.
//!
//! Covers the integrated wait-edge protocol on the public registry boundary:
//! a deterministic multi-worker race publishes exactly one instance shared by
//! every caller, independent keys keep making progress while another key's
//! constructor is blocked (no coordination lock wraps user constructors), and
//! reciprocal and chained cross-task cycles return errors instead of
//! deadlocking, leaving every slot recoverable.
//!
//! The gate rendezvous is deterministic (the owner blocks until the test
//! releases it; constructor counters pin how many runs happened), with a
//! bounded watchdog around each scenario: a hypothetical deadlock fails the
//! test explicitly instead of hanging it.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex};

use coconsole_container::{
    ConstructorMode, DependencyGraphError, FrozenServices, ResolveError, ServiceDescriptor,
    ServiceIdentity, ServiceLifetime, Services,
};

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn lock_tests() -> std::sync::MutexGuard<'static, ()> {
    TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

mod common;
use common::{gate::Gate, run_bounded};

// --- multi-worker race -----------------------------------------------------

#[derive(Debug)]
struct RaceValue(usize);

static RACE_BUILDS: AtomicUsize = AtomicUsize::new(0);
static RACE_ARMED: AtomicBool = AtomicBool::new(false);
static RACE_GATE: Gate = Gate::new();

fn build_race() -> RaceValue {
    let attempt = RACE_BUILDS.fetch_add(1, Ordering::SeqCst) + 1;
    if attempt == 1 && RACE_ARMED.load(Ordering::SeqCst) {
        RACE_GATE.owner_block();
    }
    RaceValue(attempt)
}

const RACE_ID: ServiceIdentity<RaceValue> = ServiceIdentity::new("race");

#[test]
fn deterministic_multi_worker_race_publishes_one_instance() {
    let _guard = lock_tests();
    RACE_BUILDS.store(0, Ordering::SeqCst);
    RACE_ARMED.store(true, Ordering::SeqCst);
    RACE_GATE.reset();

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            RACE_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_race as fn() -> RaceValue,
        ))
        .unwrap();
    let registry = services.freeze();

    let handles: Vec<Arc<RaceValue>> = run_bounded(move || {
        std::thread::scope(|scope| {
            let owner = scope.spawn(|| {
                registry
                    .resolve_singleton::<RaceValue, fn() -> RaceValue>(RACE_ID)
                    .expect("owner publishes")
            });
            RACE_GATE.wait_owner_blocked();
            let waiters: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        RACE_GATE.waiter_ready();
                        registry
                            .resolve_singleton::<RaceValue, fn() -> RaceValue>(RACE_ID)
                            .expect("waiter shares the published instance")
                    })
                })
                .collect();
            RACE_GATE.wait_waiters_ready(4);
            RACE_GATE.release();
            let mut handles = vec![owner.join().expect("owner finished")];
            handles.extend(
                waiters
                    .into_iter()
                    .map(|w| w.join().expect("waiter finished")),
            );
            handles
        })
    });
    RACE_ARMED.store(false, Ordering::SeqCst);

    assert_eq!(
        RACE_BUILDS.load(Ordering::SeqCst),
        1,
        "exactly one successful construction"
    );
    assert!(
        handles
            .iter()
            .all(|handle| Arc::ptr_eq(handle, &handles[0])),
        "every caller receives the same Arc"
    );
    assert_eq!(handles[0].0, 1, "the published value is the first build");
}

// --- independent keys ------------------------------------------------------

#[derive(Debug)]
struct IndependentA;

#[derive(Debug)]
struct IndependentB;

static A_BUILDS: AtomicUsize = AtomicUsize::new(0);
static B_BUILDS: AtomicUsize = AtomicUsize::new(0);
static A_ARMED: AtomicBool = AtomicBool::new(false);
static A_GATE: Gate = Gate::new();

fn build_independent_a() -> IndependentA {
    let attempt = A_BUILDS.fetch_add(1, Ordering::SeqCst) + 1;
    if attempt == 1 && A_ARMED.load(Ordering::SeqCst) {
        A_GATE.owner_block();
    }
    IndependentA
}

fn build_independent_b() -> IndependentB {
    B_BUILDS.fetch_add(1, Ordering::SeqCst);
    IndependentB
}

const INDEPENDENT_A_ID: ServiceIdentity<IndependentA> = ServiceIdentity::new("independent_a");
const INDEPENDENT_B_ID: ServiceIdentity<IndependentB> = ServiceIdentity::new("independent_b");

#[test]
fn independent_keys_make_progress_while_a_constructor_is_blocked() {
    let _guard = lock_tests();
    A_BUILDS.store(0, Ordering::SeqCst);
    B_BUILDS.store(0, Ordering::SeqCst);
    A_ARMED.store(true, Ordering::SeqCst);
    A_GATE.reset();

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            INDEPENDENT_A_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_independent_a as fn() -> IndependentA,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            INDEPENDENT_B_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_independent_b as fn() -> IndependentB,
        ))
        .unwrap();
    let registry = services.freeze();

    let resolved_b: Arc<IndependentB> = run_bounded(move || {
        std::thread::scope(|scope| {
            let owner = scope.spawn(|| {
                registry
                    .resolve_singleton::<IndependentA, fn() -> IndependentA>(INDEPENDENT_A_ID)
                    .expect("A resolves")
            });
            A_GATE.wait_owner_blocked();
            // While A's constructor runs blocked, an unrelated key must still
            // resolve: no coordination lock may wrap user constructors.
            let resolved_b = registry
                .resolve_singleton::<IndependentB, fn() -> IndependentB>(INDEPENDENT_B_ID)
                .expect("independent key B resolves while A is building");
            A_GATE.release();
            owner.join().expect("A owner finished");
            resolved_b
        })
    });
    A_ARMED.store(false, Ordering::SeqCst);

    assert_eq!(A_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(B_BUILDS.load(Ordering::SeqCst), 1);
    let _ = resolved_b;
}

// --- cross-task cycles -----------------------------------------------------

#[derive(Debug)]
struct CycleA;

#[derive(Debug)]
struct CycleB;

#[derive(Debug)]
struct CycleC;

static A_FIRST: AtomicBool = AtomicBool::new(true);
static B_FIRST: AtomicBool = AtomicBool::new(true);
static C_FIRST: AtomicBool = AtomicBool::new(true);
static CYCLE_ENABLED: AtomicBool = AtomicBool::new(true);
static PAIR_BARRIER: Barrier = Barrier::new(2);
static CHAIN_BARRIER: Barrier = Barrier::new(3);
static CYCLE_PATHS: Mutex<Vec<Vec<&'static str>>> = Mutex::new(Vec::new());

const CYCLE_A_ID: ServiceIdentity<CycleA> = ServiceIdentity::new("cycle_a");
const CYCLE_B_ID: ServiceIdentity<CycleB> = ServiceIdentity::new("cycle_b");
const CYCLE_C_ID: ServiceIdentity<CycleC> = ServiceIdentity::new("cycle_c");

fn record_nested_cycle<T>(result: &Result<T, ResolveError<&'static str>>) {
    if let Err(ResolveError::Graph {
        error: DependencyGraphError::Cycle { path },
    }) = result
    {
        CYCLE_PATHS
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(path.clone());
    }
}

fn build_cycle_a(services: &FrozenServices) -> Result<CycleA, &'static str> {
    if A_FIRST.swap(false, Ordering::SeqCst) {
        PAIR_BARRIER.wait();
    }
    if CYCLE_ENABLED.load(Ordering::SeqCst) {
        let nested = services
            .resolve_singleton::<CycleB, fn(&FrozenServices) -> Result<CycleB, &'static str>>(
                CYCLE_B_ID,
            );
        record_nested_cycle(&nested);
        nested.map_err(|_| "cycle")?;
    }
    Ok(CycleA)
}

fn build_cycle_b(services: &FrozenServices) -> Result<CycleB, &'static str> {
    if B_FIRST.swap(false, Ordering::SeqCst) {
        PAIR_BARRIER.wait();
    }
    if CYCLE_ENABLED.load(Ordering::SeqCst) {
        let nested = services
            .resolve_singleton::<CycleA, fn(&FrozenServices) -> Result<CycleA, &'static str>>(
                CYCLE_A_ID,
            );
        record_nested_cycle(&nested);
        nested.map_err(|_| "cycle")?;
    }
    Ok(CycleB)
}

fn reset_cycle_state() {
    A_FIRST.store(true, Ordering::SeqCst);
    B_FIRST.store(true, Ordering::SeqCst);
    C_FIRST.store(true, Ordering::SeqCst);
    CYCLE_ENABLED.store(true, Ordering::SeqCst);
    CYCLE_PATHS
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clear();
}

fn cross_task_paths() -> Vec<Vec<&'static str>> {
    CYCLE_PATHS
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .iter()
        .filter(|path| path.len() > 2)
        .cloned()
        .collect()
}

fn cycle_registry() -> FrozenServices {
    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            CYCLE_A_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_cycle_a as fn(&FrozenServices) -> Result<CycleA, &'static str>,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            CYCLE_B_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_cycle_b as fn(&FrozenServices) -> Result<CycleB, &'static str>,
        ))
        .unwrap();
    services.freeze()
}

#[test]
fn reciprocal_concurrent_cycle_returns_without_deadlock() {
    let _guard = lock_tests();
    reset_cycle_state();
    let registry = cycle_registry();

    let (a, b, recovered) = run_bounded(move || {
        std::thread::scope(|scope| {
            let ta = scope.spawn(|| {
                registry.resolve_singleton::<CycleA, fn(&FrozenServices) -> Result<CycleA, &'static str>>(
                    CYCLE_A_ID,
                )
            });
            let tb = scope.spawn(|| {
                registry.resolve_singleton::<CycleB, fn(&FrozenServices) -> Result<CycleB, &'static str>>(
                    CYCLE_B_ID,
                )
            });
            let a = ta.join().expect("A thread finished");
            let b = tb.join().expect("B thread finished");
            // Both slots released their failed attempts: a fresh attempt
            // publishes once the constructors stop depending on each other.
            CYCLE_ENABLED.store(false, Ordering::SeqCst);
            let recovered_a = registry
                .resolve_singleton::<CycleA, fn(&FrozenServices) -> Result<CycleA, &'static str>>(
                    CYCLE_A_ID,
                )
                .expect("A recovers after the cycle");
            let recovered_b = registry
                .resolve_singleton::<CycleB, fn(&FrozenServices) -> Result<CycleB, &'static str>>(
                    CYCLE_B_ID,
                )
                .expect("B recovers after the cycle");
            (a, b, (recovered_a, recovered_b))
        })
    });

    assert!(
        a.is_err() && b.is_err(),
        "a cycle cannot publish: {a:?} {b:?}"
    );
    let paths = cross_task_paths();
    assert!(
        !paths.is_empty(),
        "at least one waiter must observe the cross-task cycle"
    );
    for path in &paths {
        assert_eq!(
            path.first(),
            path.last(),
            "the cycle path is closed: {path:?}"
        );
    }
    let _ = recovered;
}

fn build_chain_a(services: &FrozenServices) -> Result<CycleA, &'static str> {
    if A_FIRST.swap(false, Ordering::SeqCst) {
        CHAIN_BARRIER.wait();
    }
    if CYCLE_ENABLED.load(Ordering::SeqCst) {
        let nested = services
            .resolve_singleton::<CycleB, fn(&FrozenServices) -> Result<CycleB, &'static str>>(
                CYCLE_B_ID,
            );
        record_nested_cycle(&nested);
        nested.map_err(|_| "chain")?;
    }
    Ok(CycleA)
}

fn build_chain_b(services: &FrozenServices) -> Result<CycleB, &'static str> {
    if B_FIRST.swap(false, Ordering::SeqCst) {
        CHAIN_BARRIER.wait();
    }
    if CYCLE_ENABLED.load(Ordering::SeqCst) {
        let nested = services
            .resolve_singleton::<CycleC, fn(&FrozenServices) -> Result<CycleC, &'static str>>(
                CYCLE_C_ID,
            );
        record_nested_cycle(&nested);
        nested.map_err(|_| "chain")?;
    }
    Ok(CycleB)
}

fn build_chain_c(services: &FrozenServices) -> Result<CycleC, &'static str> {
    if C_FIRST.swap(false, Ordering::SeqCst) {
        CHAIN_BARRIER.wait();
    }
    if CYCLE_ENABLED.load(Ordering::SeqCst) {
        let nested = services
            .resolve_singleton::<CycleA, fn(&FrozenServices) -> Result<CycleA, &'static str>>(
                CYCLE_A_ID,
            );
        record_nested_cycle(&nested);
        nested.map_err(|_| "chain")?;
    }
    Ok(CycleC)
}

fn chain_registry() -> FrozenServices {
    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            CYCLE_A_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_chain_a as fn(&FrozenServices) -> Result<CycleA, &'static str>,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            CYCLE_B_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_chain_b as fn(&FrozenServices) -> Result<CycleB, &'static str>,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            CYCLE_C_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_chain_c as fn(&FrozenServices) -> Result<CycleC, &'static str>,
        ))
        .unwrap();
    services.freeze()
}

#[test]
fn chained_concurrent_cycle_returns_without_deadlock() {
    let _guard = lock_tests();
    reset_cycle_state();
    let registry = chain_registry();

    let (a, b, c) = run_bounded(move || {
        std::thread::scope(|scope| {
            let ta = scope.spawn(|| {
                registry.resolve_singleton::<CycleA, fn(&FrozenServices) -> Result<CycleA, &'static str>>(
                    CYCLE_A_ID,
                )
            });
            let tb = scope.spawn(|| {
                registry.resolve_singleton::<CycleB, fn(&FrozenServices) -> Result<CycleB, &'static str>>(
                    CYCLE_B_ID,
                )
            });
            let tc = scope.spawn(|| {
                registry.resolve_singleton::<CycleC, fn(&FrozenServices) -> Result<CycleC, &'static str>>(
                    CYCLE_C_ID,
                )
            });
            let a = ta.join().expect("A thread finished");
            let b = tb.join().expect("B thread finished");
            let c = tc.join().expect("C thread finished");
            CYCLE_ENABLED.store(false, Ordering::SeqCst);
            for (name, resolved) in [
                (
                    "cycle_a",
                    registry
                        .resolve_singleton::<CycleA, fn(&FrozenServices) -> Result<CycleA, &'static str>>(
                            CYCLE_A_ID,
                        )
                        .is_ok(),
                ),
                (
                    "cycle_b",
                    registry
                        .resolve_singleton::<CycleB, fn(&FrozenServices) -> Result<CycleB, &'static str>>(
                            CYCLE_B_ID,
                        )
                        .is_ok(),
                ),
                (
                    "cycle_c",
                    registry
                        .resolve_singleton::<CycleC, fn(&FrozenServices) -> Result<CycleC, &'static str>>(
                            CYCLE_C_ID,
                        )
                        .is_ok(),
                ),
            ] {
                assert!(resolved, "{name} recovers after the chain cycle");
            }
            (a, b, c)
        })
    });

    assert!(
        a.is_err() && b.is_err() && c.is_err(),
        "a cycle cannot publish: {a:?} {b:?} {c:?}"
    );
    let paths = cross_task_paths();
    assert!(
        !paths.is_empty(),
        "the wait-for walk must close the chain cycle"
    );
    for path in &paths {
        assert_eq!(
            path.first(),
            path.last(),
            "the cycle path is closed: {path:?}"
        );
    }
}
