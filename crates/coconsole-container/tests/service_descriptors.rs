//! Representative typed fixture for service descriptor metadata (issue #128).
//!
//! This fixture proves the descriptor contract compiles and can be inspected
//! without executing constructor code.

use std::any::TypeId;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole_container::{
    ConstructorMode, DependencyKind, DependencyRequest, ServiceDescriptor, ServiceIdentity,
    ServiceLifetime,
};

struct Database {
    _name: &'static str,
}

struct Cache {
    _db: Database,
}

static SYNC_CTOR_CALLS: AtomicUsize = AtomicUsize::new(0);
static ASYNC_CTOR_CALLS: AtomicUsize = AtomicUsize::new(0);

fn build_database() -> Database {
    SYNC_CTOR_CALLS.fetch_add(1, Ordering::Relaxed);
    Database { _name: "db" }
}

async fn build_cache(_db: Database) -> Arc<Cache> {
    ASYNC_CTOR_CALLS.fetch_add(1, Ordering::Relaxed);
    Arc::new(Cache {
        _db: Database { _name: "db" },
    })
}

#[test]
fn sync_transient_descriptor_is_inspectable_without_constructing() {
    const DB_ID: ServiceIdentity<Database> = ServiceIdentity::new("database");
    const DEPS: &[DependencyRequest] = &[];

    const DESCRIPTOR: ServiceDescriptor<Database, fn() -> Database> = ServiceDescriptor::new(
        DB_ID,
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        DEPS,
        build_database,
    );

    assert_eq!(DESCRIPTOR.identity().name(), "database");
    assert_eq!(DESCRIPTOR.lifetime(), ServiceLifetime::Transient);
    assert_eq!(DESCRIPTOR.constructor_mode(), ConstructorMode::Sync);
    assert!(DESCRIPTOR.dependencies().is_empty());
    assert_eq!(SYNC_CTOR_CALLS.load(Ordering::Relaxed), 0);

    // The invocation contract is opaque but present; this proves it is carried
    // without executing it.
    let _invocation = DESCRIPTOR.invocation();
    assert_eq!(SYNC_CTOR_CALLS.load(Ordering::Relaxed), 0);
}

type BuildCache = fn(Database) -> std::future::Ready<Arc<Cache>>;

#[test]
fn async_shared_descriptor_distinguishes_dependency_requirements() {
    const DB_ID: ServiceIdentity<Database> = ServiceIdentity::new("database");
    const CACHE_ID: ServiceIdentity<Arc<Cache>> = ServiceIdentity::new("cache");
    const DEPS: &[DependencyRequest] = &[
        DependencyRequest::required_typed(
            DB_ID.as_ref(),
            TypeId::of::<Database>(),
            coconsole_container::DependencyOwnership::Owned,
        ),
        DependencyRequest::optional_typed(
            ServiceIdentity::<String>::new("feature-flag").as_ref(),
            TypeId::of::<String>(),
            coconsole_container::DependencyOwnership::Owned,
        ),
    ];

    // The invocation is an opaque async constructor contract; it is not polled.
    const DESCRIPTOR: ServiceDescriptor<Arc<Cache>, BuildCache> = ServiceDescriptor::new(
        CACHE_ID,
        ServiceLifetime::Singleton,
        ConstructorMode::Async,
        DEPS,
        |db| std::future::ready(Arc::new(Cache { _db: db })),
    );

    assert_eq!(DESCRIPTOR.identity().name(), "cache");
    assert_eq!(DESCRIPTOR.lifetime(), ServiceLifetime::Singleton);
    assert_eq!(DESCRIPTOR.constructor_mode(), ConstructorMode::Async);

    let deps = DESCRIPTOR.dependencies();
    assert_eq!(deps.len(), 2);
    assert_eq!(deps[0].identity().name(), "database");
    assert_eq!(deps[0].kind(), DependencyKind::Required);
    assert_eq!(deps[1].identity().name(), "feature-flag");
    assert_eq!(deps[1].kind(), DependencyKind::Optional);

    let _invocation = DESCRIPTOR.invocation();
    assert_eq!(ASYNC_CTOR_CALLS.load(Ordering::Relaxed), 0);
    let _ = build_cache;
}
