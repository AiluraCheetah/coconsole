//! Static declared dependency graph projection (issue #133).

use std::any::TypeId;
use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole_container::{
    ConstructorMode, DependencyGraph, DependencyKind, DependencyRequest, ServiceDescriptor,
    ServiceIdentity, ServiceLifetime, Services,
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

    fn erase() -> Box<dyn std::any::Any> {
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
