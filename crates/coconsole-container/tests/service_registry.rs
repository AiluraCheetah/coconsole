//! Freeze semantics for the service registry (issue #132 / 04.05).

use std::any::TypeId;
use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole_container::{
    ConstructorMode, DependencyRequest, ServiceDescriptor, ServiceIdentity, ServiceLifetime,
    ServiceRegistrationError, Services,
};

struct Cache;
struct Db;

static CTOR_CALLS: AtomicUsize = AtomicUsize::new(0);

fn build_cache() -> Cache {
    CTOR_CALLS.fetch_add(1, Ordering::SeqCst);
    Cache
}

fn build_db() -> Db {
    CTOR_CALLS.fetch_add(1, Ordering::SeqCst);
    Db
}

#[test]
fn freeze_seals_lookups_and_preserves_the_same_descriptors_without_running_constructors() {
    CTOR_CALLS.store(0, Ordering::SeqCst);

    const CACHE_ID: ServiceIdentity<Cache> = ServiceIdentity::new("cache");
    const DB_ID: ServiceIdentity<Db> = ServiceIdentity::new("db");
    const DB_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        CACHE_ID.as_ref(),
        TypeId::of::<Cache>(),
        coconsole_container::DependencyOwnership::Owned,
    )];

    let cache = ServiceDescriptor::generated(
        CACHE_ID,
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        &[],
        build_cache as fn() -> Cache,
    );
    let db = ServiceDescriptor::generated(
        DB_ID,
        ServiceLifetime::Singleton,
        ConstructorMode::Sync,
        DB_DEPS,
        build_db as fn() -> Db,
    );

    let mut services = Services::new();
    services.register(cache).unwrap();
    services.register(db).unwrap();

    let registry = services.freeze();

    assert_eq!(registry.len(), 2);
    assert!(registry.contains("cache"));
    assert!(registry.contains("db"));
    assert!(!registry.contains("missing"));

    assert_eq!(
        registry.descriptor::<Cache, fn() -> Cache>(CACHE_ID),
        Some(&cache)
    );
    assert_eq!(registry.descriptor::<Db, fn() -> Db>(DB_ID), Some(&db));
    assert_eq!(
        registry
            .descriptor::<Db, fn() -> Db>(DB_ID)
            .unwrap()
            .dependencies(),
        DB_DEPS
    );
    assert_eq!(
        registry
            .descriptor::<Db, fn() -> Db>(DB_ID)
            .unwrap()
            .lifetime(),
        ServiceLifetime::Singleton
    );

    // Freeze and sealed lookups must not construct services.
    assert_eq!(CTOR_CALLS.load(Ordering::SeqCst), 0);
}

#[test]
fn builder_errors_remain_distinct_from_a_usable_frozen_registry() {
    fn build() -> Cache {
        Cache
    }

    let not_generated = ServiceDescriptor::new(
        ServiceIdentity::<Cache>::new("manual"),
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        &[],
        build as fn() -> Cache,
    );
    let generated = ServiceDescriptor::generated(
        ServiceIdentity::<Cache>::new("cache"),
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        &[],
        build as fn() -> Cache,
    );

    let mut services = Services::new();
    let err = services.register(not_generated).unwrap_err();
    assert_eq!(
        err,
        ServiceRegistrationError::NotGenerated { name: "manual" }
    );
    assert!(services.is_empty());

    services.register(generated).unwrap();
    let dup = services.register(generated).unwrap_err();
    assert_eq!(dup, ServiceRegistrationError::Duplicate { name: "cache" });

    // A registration error does not poison the builder; freezing produces a
    // usable registry with the accepted declarations.
    let registry = services.freeze();
    assert_eq!(registry.len(), 1);
    assert_eq!(
        registry.descriptor::<Cache, fn() -> Cache>(ServiceIdentity::<Cache>::new("cache")),
        Some(&generated)
    );
}

const NO_DEPS: &[DependencyRequest] = &[];

fn build_one() -> u32 {
    1
}

fn descriptor(
    name: &'static str,
    lifetime: ServiceLifetime,
    mode: ConstructorMode,
    deps: &'static [DependencyRequest],
    invocation: fn() -> u32,
    generated: bool,
) -> ServiceDescriptor<u32, fn() -> u32> {
    if generated {
        ServiceDescriptor::generated(ServiceIdentity::new(name), lifetime, mode, deps, invocation)
    } else {
        ServiceDescriptor::new(ServiceIdentity::new(name), lifetime, mode, deps, invocation)
    }
}

#[test]
fn registries_report_emptiness_and_names() {
    let empty = Services::new();
    assert!(empty.is_empty());
    let empty_frozen = empty.freeze();
    assert!(empty_frozen.is_empty());
    assert!(empty_frozen.dependency_graph().is_empty());
    assert!(empty_frozen.dependency_graph().nodes().is_empty());

    let mut services = Services::new();
    services
        .register(descriptor(
            "svc",
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            NO_DEPS,
            build_one,
            true,
        ))
        .unwrap();
    assert!(!services.is_empty());
    let frozen = services.freeze();
    assert!(!frozen.is_empty());
    let graph = frozen.dependency_graph();
    assert!(!graph.is_empty());
    assert_eq!(graph.nodes().len(), 1);
    assert_eq!(graph.nodes()[0].name, "svc");
}

#[test]
fn registry_debug_formats_name_the_registry() {
    let services = Services::new();
    assert!(format!("{services:?}").contains("Services"));
    let frozen = services.freeze();
    assert!(format!("{frozen:?}").contains("FrozenServices"));
}
