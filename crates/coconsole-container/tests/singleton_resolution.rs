//! Singleton resolution (issue #135 / 04.07).
//!
//! Proves baseline synchronous lazy singleton resolution through the frozen
//! registry: one shared `Arc<T>` per registry, lazy construction, no
//! construction on registration/freeze, and clear rejection when a singleton is
//! requested as an owned transient.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole_container::{
    ConstructorMode, ResolveError, ServiceDescriptor, ServiceIdentity, ServiceLifetime, Services,
};

#[derive(Debug)]
struct Cache {
    id: usize,
}

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
static BUILDS: AtomicUsize = AtomicUsize::new(0);
static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn build_cache() -> Cache {
    BUILDS.fetch_add(1, Ordering::SeqCst);
    Cache {
        id: NEXT_ID.fetch_add(1, Ordering::SeqCst) + 1,
    }
}

fn reset() {
    NEXT_ID.store(0, Ordering::SeqCst);
    BUILDS.store(0, Ordering::SeqCst);
}

#[test]
fn resolves_singleton_as_shared_arc_lazily_and_rejects_owned_request() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    reset();

    const CACHE_ID: ServiceIdentity<Cache> = ServiceIdentity::new("cache");

    let descriptor = ServiceDescriptor::generated(
        CACHE_ID,
        ServiceLifetime::Singleton,
        ConstructorMode::Sync,
        &[],
        build_cache as fn() -> Cache,
    );

    let mut services = Services::new();
    services.register(descriptor).unwrap();
    let registry = services.freeze();

    // Registration and freeze must not construct the singleton.
    assert_eq!(BUILDS.load(Ordering::SeqCst), 0);

    let first: Arc<Cache> = registry
        .resolve_singleton::<Cache, fn() -> Cache>(CACHE_ID)
        .expect("singleton resolves");
    let second: Arc<Cache> = registry
        .resolve_singleton::<Cache, fn() -> Cache>(CACHE_ID)
        .expect("singleton resolves again");

    // Two requests return handles to one allocation.
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(first.id, 1);
    assert_eq!(second.id, 1);
    assert_eq!(BUILDS.load(Ordering::SeqCst), 1);

    // A separate registry creates a distinct instance.
    let mut other_services = Services::new();
    other_services.register(descriptor).unwrap();
    let other_registry = other_services.freeze();
    let other: Arc<Cache> = other_registry
        .resolve_singleton::<Cache, fn() -> Cache>(CACHE_ID)
        .expect("singleton resolves in separate registry");
    assert!(!Arc::ptr_eq(&first, &other));
    assert_eq!(other.id, 2);
    assert_eq!(BUILDS.load(Ordering::SeqCst), 2);

    // Requesting an owned singleton fails clearly.
    let err = registry
        .resolve_transient::<Cache, fn() -> Cache>(CACHE_ID)
        .expect_err("owned singleton request must fail");
    assert_eq!(
        err,
        ResolveError::LifetimeMismatch {
            name: "cache",
            found: ServiceLifetime::Singleton,
        }
    );
}

fn build_failing() -> Result<Cache, &'static str> {
    BUILDS.fetch_add(1, Ordering::SeqCst);
    Err("boom")
}

#[test]
fn singleton_constructor_failure_is_reported_and_allows_retry() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    reset();

    const CACHE_ID: ServiceIdentity<Cache> = ServiceIdentity::new("cache");

    let descriptor = ServiceDescriptor::generated(
        CACHE_ID,
        ServiceLifetime::Singleton,
        ConstructorMode::Sync,
        &[],
        build_failing as fn() -> Result<Cache, &'static str>,
    );

    let mut services = Services::new();
    services.register(descriptor).unwrap();
    let registry = services.freeze();

    let err = registry
        .resolve_singleton::<Cache, fn() -> Result<Cache, &'static str>>(CACHE_ID)
        .expect_err("failing constructor must fail");
    assert!(matches!(err, ResolveError::Constructor("boom")));
    assert_eq!(BUILDS.load(Ordering::SeqCst), 1);

    // Failure is not cached: a later attempt runs the constructor again.
    let err = registry
        .resolve_singleton::<Cache, fn() -> Result<Cache, &'static str>>(CACHE_ID)
        .expect_err("failing constructor must fail again");
    assert!(matches!(err, ResolveError::Constructor("boom")));
    assert_eq!(BUILDS.load(Ordering::SeqCst), 2);
}

#[test]
fn resolving_transient_as_singleton_fails_clearly() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    reset();

    const LOCAL_ID: ServiceIdentity<Cache> = ServiceIdentity::new("local");
    let descriptor = ServiceDescriptor::generated(
        LOCAL_ID,
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        &[],
        build_cache as fn() -> Cache,
    );

    let mut services = Services::new();
    services.register(descriptor).unwrap();
    let registry = services.freeze();

    let err = registry
        .resolve_singleton::<Cache, fn() -> Cache>(LOCAL_ID)
        .expect_err("transient must not resolve as singleton");
    assert_eq!(
        err,
        ResolveError::LifetimeMismatch {
            name: "local",
            found: ServiceLifetime::Transient,
        }
    );
    assert_eq!(BUILDS.load(Ordering::SeqCst), 0);
}
