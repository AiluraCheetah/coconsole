//! Static declared dependency graph projection (issue #133).

use std::any::TypeId;
use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole_container::{
    ConstructorMode, DependencyGraph, DependencyKind, DependencyRequest, ServiceDescriptor,
    ServiceIdentity, ServiceIdentityRef, ServiceLifetime, Services,
};

struct Db;
struct Cache {
    _db: Db,
}

static SYNC_CALLS: AtomicUsize = AtomicUsize::new(0);
static ASYNC_CALLS: AtomicUsize = AtomicUsize::new(0);

fn build_db() -> Db {
    SYNC_CALLS.fetch_add(1, Ordering::Relaxed);
    Db
}

fn build_cache(_db: Db) -> Cache {
    ASYNC_CALLS.fetch_add(1, Ordering::Relaxed);
    Cache { _db }
}

#[test]
fn mixed_graph_preserves_identity_ownership_edges_and_absence() {
    const DB: ServiceIdentity<Db> = ServiceIdentity::new("db");
    const CACHE: ServiceIdentity<Cache> = ServiceIdentity::new("cache");
    const FLAG: ServiceIdentity<i32> = ServiceIdentity::new("flag");
    const DEPS: &[DependencyRequest] = &[
        DependencyRequest::required_typed(
            DB.as_ref(),
            TypeId::of::<Db>(),
            coconsole_container::DependencyOwnership::Owned,
        ),
        DependencyRequest::optional_typed(
            FLAG.as_ref(),
            TypeId::of::<i32>(),
            coconsole_container::DependencyOwnership::Owned,
        ),
    ];

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            DB,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_db as fn() -> Db,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            CACHE,
            ServiceLifetime::Singleton,
            ConstructorMode::Async,
            DEPS,
            build_cache as fn(Db) -> Cache,
        ))
        .unwrap();
    let registry = services.freeze();

    let graph: DependencyGraph = registry.dependency_graph();
    assert_eq!(graph.len(), 2);
    assert_eq!(SYNC_CALLS.load(Ordering::Relaxed), 0);
    assert_eq!(ASYNC_CALLS.load(Ordering::Relaxed), 0);

    let db = &graph[0];
    assert_eq!(db.name, "db");
    assert_eq!(db.type_id, TypeId::of::<Db>());
    assert_eq!(db.lifetime, ServiceLifetime::Transient);
    assert_eq!(db.constructor_mode, ConstructorMode::Sync);
    assert!(db.dependencies.is_empty());
    assert!(db.binding_target.is_none());

    let cache = &graph[1];
    assert_eq!(cache.name, "cache");
    assert_eq!(cache.type_id, TypeId::of::<Cache>());
    assert_eq!(cache.lifetime, ServiceLifetime::Singleton);
    assert_eq!(cache.constructor_mode, ConstructorMode::Async);
    assert_eq!(cache.dependencies.len(), 2);
    assert_eq!(cache.dependencies[0].identity().name(), "db");
    assert_eq!(cache.dependencies[0].kind(), DependencyKind::Required);
    assert_eq!(cache.dependencies[1].identity().name(), "flag");
    assert_eq!(cache.dependencies[1].kind(), DependencyKind::Optional);

    assert!(!registry.contains("flag"));
    assert!(graph.iter().all(|node| node.name != "flag"));
}

#[test]
fn trait_binding_is_linked_and_constructors_do_not_run() {
    const LOCAL: ServiceIdentity<i32> = ServiceIdentity::new("local");

    fn erase() -> Box<dyn std::any::Any + Send + Sync> {
        Box::new(())
    }
    const BINDING: coconsole_container::GeneratedBinding =
        coconsole_container::generated_binding("reader", "local", TypeId::of::<i32>(), erase);
    static BINDINGS: &[coconsole_container::GeneratedBinding] = &[BINDING];

    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                LOCAL,
                ServiceLifetime::Singleton,
                ConstructorMode::Sync,
                &[],
                || 7_i32,
            )
            .with_generated_bindings(BINDINGS),
        )
        .unwrap();
    let registry = services.freeze();

    let graph = registry.dependency_graph();
    assert_eq!(graph.len(), 2);
    assert_eq!(graph[0].name, "local");
    assert_eq!(graph[0].binding_target, None);
    assert_eq!(graph[1].name, "reader");
    assert_eq!(graph[1].binding_target, Some("local"));
    assert_eq!(graph[1].type_id, TypeId::of::<i32>());
    assert_eq!(graph[1].lifetime, ServiceLifetime::Singleton);
}

#[test]
fn missing_required_target_is_rejected() {
    struct A;
    struct B {
        _a: A,
    }
    static A_CALLS: AtomicUsize = AtomicUsize::new(0);
    static B_CALLS: AtomicUsize = AtomicUsize::new(0);
    fn build_a() -> A {
        A_CALLS.fetch_add(1, Ordering::SeqCst);
        A
    }
    fn build_b(_a: A) -> B {
        B_CALLS.fetch_add(1, Ordering::SeqCst);
        B { _a }
    }

    const A_ID: ServiceIdentity<A> = ServiceIdentity::new("a");
    const B_ID: ServiceIdentity<B> = ServiceIdentity::new("b");
    // b requires "missing", which is not registered
    const B_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        ServiceIdentityRef::new("missing"),
        TypeId::of::<A>(),
        coconsole_container::DependencyOwnership::Owned,
    )];

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            A_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_a as fn() -> A,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            B_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            B_DEPS,
            build_b as fn(A) -> B,
        ))
        .unwrap();
    let registry = services.freeze();
    let err = registry.validate().unwrap_err();
    match err {
        coconsole_container::DependencyGraphError::MissingRequired {
            service,
            dependency,
        } => {
            assert_eq!(service, "b");
            assert_eq!(dependency, "missing");
        }
        other => panic!("unexpected error: {other:?}"),
    }
    // prove no construction
    assert_eq!(A_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(B_CALLS.load(Ordering::SeqCst), 0);
    // integrated path also fails without constructing
    let r = registry.resolve_transient::<A, fn() -> A>(A_ID);
    assert!(r.is_err());
    assert_eq!(A_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(B_CALLS.load(Ordering::SeqCst), 0);
}

#[test]
fn optional_absent_vs_wrong_type_or_ownership_when_present() {
    struct A;
    struct B;
    const A_ID: ServiceIdentity<A> = ServiceIdentity::new("a");
    const B_ID: ServiceIdentity<B> = ServiceIdentity::new("b");

    // a is transient, b depends optionally on a but requests Shared (singleton) ownership
    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            A_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            || A,
        ))
        .unwrap();
    const DEPS: &[DependencyRequest] = &[DependencyRequest::optional_typed(
        A_ID.as_ref(),
        TypeId::of::<A>(),
        coconsole_container::DependencyOwnership::Shared,
    )];
    services
        .register(ServiceDescriptor::generated(
            B_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            DEPS,
            || B,
        ))
        .unwrap();
    let registry = services.freeze();
    // present but ownership mismatch
    let err = registry.validate().unwrap_err();
    assert!(matches!(
        err,
        coconsole_container::DependencyGraphError::OwnershipMismatch { .. }
    ));

    // absent optional target: no error from graph validation
    let mut services2 = Services::new();
    const C_ID: ServiceIdentity<B> = ServiceIdentity::new("c");
    const DEPS2: &[DependencyRequest] = &[DependencyRequest::optional_typed(
        ServiceIdentityRef::new("nope"),
        TypeId::of::<A>(),
        coconsole_container::DependencyOwnership::Owned,
    )];
    services2
        .register(ServiceDescriptor::generated(
            C_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            DEPS2,
            || B,
        ))
        .unwrap();
    let registry2 = services2.freeze();
    assert!(registry2.validate().is_ok());
}

#[test]
fn sync_sync_async_precise_failing_path() {
    struct S1;
    struct S2;
    struct A;

    const I1: ServiceIdentity<S1> = ServiceIdentity::new("s1");
    const I2: ServiceIdentity<S2> = ServiceIdentity::new("s2");
    const IA: ServiceIdentity<A> = ServiceIdentity::new("a");
    const ROOT_ID: ServiceIdentity<S1> = ServiceIdentity::new("root");

    const S2_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        IA.as_ref(),
        TypeId::of::<A>(),
        coconsole_container::DependencyOwnership::Owned,
    )];
    const ROOT_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        I2.as_ref(),
        TypeId::of::<S2>(),
        coconsole_container::DependencyOwnership::Owned,
    )];

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            ROOT_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            ROOT_DEPS,
            || S1,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            I2,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            S2_DEPS,
            |_a: A| S2,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            IA,
            ServiceLifetime::Transient,
            ConstructorMode::Async,
            &[],
            || A,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            I1,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            || S1,
        ))
        .unwrap();
    let registry = services.freeze();
    let err = registry.validate().unwrap_err();
    match err {
        coconsole_container::DependencyGraphError::SyncAsyncIncompatibility { path } => {
            assert_eq!(path, vec!["root", "s2", "a"]);
        }
        other => panic!("unexpected: {other:?}"),
    }
}

#[test]
fn successful_mixed_graph_validates() {
    struct Db;
    struct Cache {
        _db: Db,
    }
    const DB_ID: ServiceIdentity<Db> = ServiceIdentity::new("db");
    const CACHE_ID: ServiceIdentity<Cache> = ServiceIdentity::new("cache");
    const DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        DB_ID.as_ref(),
        TypeId::of::<Db>(),
        coconsole_container::DependencyOwnership::Owned,
    )];
    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            DB_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            || Db,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            CACHE_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Async,
            DEPS,
            |db: Db| Cache { _db: db },
        ))
        .unwrap();
    let registry = services.freeze();
    assert!(registry.validate().is_ok());
    // integrated resolution of cache would construct; but validation alone doesn't
}
