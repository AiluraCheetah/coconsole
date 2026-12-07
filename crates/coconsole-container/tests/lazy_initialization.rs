//! Lazy initialization across service graphs (issue #141 / 04.13).
//!
//! Verifies demand-driven construction: registration, freeze and graph
//! validation construct nothing; resolving a root constructs only its
//! reachable dependencies; an unused branch and an absent optional stay
//! untouched. Repeat resolutions reflect transient vs. singleton counts.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole_container::{
    ConstructorMode, DependencyGraphError, DependencyOwnership, DependencyRequest,
    ServiceDescriptor, ServiceIdentity, ServiceIdentityRef, ServiceLifetime, Services,
};

struct Left;
struct Right;
struct Root {
    _left: Left,
    _right: Arc<Right>,
}
struct Unused;
struct OptionalDep;

static LEFT_BUILDS: AtomicUsize = AtomicUsize::new(0);
static RIGHT_BUILDS: AtomicUsize = AtomicUsize::new(0);
static ROOT_BUILDS: AtomicUsize = AtomicUsize::new(0);
static UNUSED_BUILDS: AtomicUsize = AtomicUsize::new(0);
static TEST_LOCK: Mutex<()> = Mutex::new(());

fn build_left() -> Left {
    LEFT_BUILDS.fetch_add(1, Ordering::SeqCst);
    Left
}

fn build_right() -> Right {
    RIGHT_BUILDS.fetch_add(1, Ordering::SeqCst);
    Right
}

fn build_unused() -> Unused {
    UNUSED_BUILDS.fetch_add(1, Ordering::SeqCst);
    Unused
}

fn build_root(left: Left, right: Arc<Right>) -> Root {
    ROOT_BUILDS.fetch_add(1, Ordering::SeqCst);
    Root {
        _left: left,
        _right: right,
    }
}

fn build_root_entry(services: &coconsole_container::FrozenServices) -> Root {
    let left = services
        .resolve_transient::<Left, fn() -> Left>(LEFT_ID)
        .expect("left resolves");
    let right = services
        .resolve_singleton::<Right, fn() -> Right>(RIGHT_ID)
        .expect("right resolves");
    build_root(left, right)
}

fn reset() {
    LEFT_BUILDS.store(0, Ordering::SeqCst);
    RIGHT_BUILDS.store(0, Ordering::SeqCst);
    ROOT_BUILDS.store(0, Ordering::SeqCst);
    UNUSED_BUILDS.store(0, Ordering::SeqCst);
}

const LEFT_ID: ServiceIdentity<Left> = ServiceIdentity::new("left");
const RIGHT_ID: ServiceIdentity<Right> = ServiceIdentity::new("right");
const ROOT_ID: ServiceIdentity<Root> = ServiceIdentity::new("root");
const UNUSED_ID: ServiceIdentity<Unused> = ServiceIdentity::new("unused");
const OPTIONAL_ID: ServiceIdentity<OptionalDep> = ServiceIdentity::new("optional");

const ROOT_DEPS: &[DependencyRequest] = &[
    DependencyRequest::required_typed(
        ServiceIdentityRef::new("left"),
        std::any::TypeId::of::<Left>(),
        DependencyOwnership::Owned,
    ),
    DependencyRequest::required_typed(
        ServiceIdentityRef::new("right"),
        std::any::TypeId::of::<Right>(),
        DependencyOwnership::Shared,
    ),
    DependencyRequest::optional_typed(
        ServiceIdentityRef::new("optional"),
        std::any::TypeId::of::<OptionalDep>(),
        DependencyOwnership::Owned,
    ),
];

#[test]
fn registration_freeze_and_validation_construct_nothing() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    reset();

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            LEFT_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_left as fn() -> Left,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            RIGHT_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_right as fn() -> Right,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            UNUSED_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_unused as fn() -> Unused,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            ROOT_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            ROOT_DEPS,
            build_root_entry as fn(&coconsole_container::FrozenServices) -> Root,
        ))
        .unwrap();

    let registry = services.freeze();
    assert!(registry.validate().is_ok());

    assert_eq!(LEFT_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(RIGHT_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(ROOT_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(UNUSED_BUILDS.load(Ordering::SeqCst), 0);
}

#[test]
fn resolving_reachable_dependencies_constructs_only_them() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    reset();

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            LEFT_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_left as fn() -> Left,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            RIGHT_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_right as fn() -> Right,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            UNUSED_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_unused as fn() -> Unused,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            ROOT_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            ROOT_DEPS,
            build_root_entry as fn(&coconsole_container::FrozenServices) -> Root,
        ))
        .unwrap();
    let registry = services.freeze();
    registry.validate().unwrap();

    // Absent optional resolves to None without construction.
    let optional = registry
        .resolve_optional_transient::<OptionalDep, fn() -> OptionalDep>(OPTIONAL_ID)
        .unwrap();
    assert!(optional.is_none());

    // Resolving the root constructs it and only its reachable dependencies.
    let _root = registry
        .resolve_singleton::<Root, fn(&coconsole_container::FrozenServices) -> Root>(ROOT_ID)
        .expect("root resolves");

    assert_eq!(ROOT_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(LEFT_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(RIGHT_BUILDS.load(Ordering::SeqCst), 1);
    // Unused branch and absent optional untouched.
    assert_eq!(UNUSED_BUILDS.load(Ordering::SeqCst), 0);
}

#[test]
fn repeat_invocations_show_transient_vs_singleton_counts() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    reset();

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            LEFT_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_left as fn() -> Left,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            RIGHT_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_right as fn() -> Right,
        ))
        .unwrap();
    let registry = services.freeze();
    registry.validate().unwrap();

    // Transient: each resolution constructs.
    let _ = registry
        .resolve_transient::<Left, fn() -> Left>(LEFT_ID)
        .unwrap();
    let _ = registry
        .resolve_transient::<Left, fn() -> Left>(LEFT_ID)
        .unwrap();
    assert_eq!(LEFT_BUILDS.load(Ordering::SeqCst), 2);

    // Singleton: first constructs, second reuses.
    let first = registry
        .resolve_singleton::<Right, fn() -> Right>(RIGHT_ID)
        .unwrap();
    let second = registry
        .resolve_singleton::<Right, fn() -> Right>(RIGHT_ID)
        .unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(RIGHT_BUILDS.load(Ordering::SeqCst), 1);
}

#[test]
fn graph_validation_rejects_missing_required_without_construction() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    reset();

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            ROOT_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            ROOT_DEPS,
            build_root_entry as fn(&coconsole_container::FrozenServices) -> Root,
        ))
        .unwrap();
    let registry = services.freeze();

    let err = registry.validate().unwrap_err();
    assert!(matches!(err, DependencyGraphError::MissingRequired { .. }));

    assert_eq!(LEFT_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(RIGHT_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(ROOT_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(UNUSED_BUILDS.load(Ordering::SeqCst), 0);
}
