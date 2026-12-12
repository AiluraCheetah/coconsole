//! Explicit replacement before freeze.

use std::any::{Any, TypeId};
use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole_container::{
    ConstructorMode, GeneratedBinding, ServiceDescriptor, ServiceIdentity, ServiceLifetime,
    ServiceRegistrationError, Services, generated_binding,
};

struct Cache(u8);
struct Db;

fn build_one() -> Cache {
    Cache(1)
}

fn build_two() -> Cache {
    Cache(2)
}

// Counters and constructors used only by
// `replacement_before_freeze_resolves_only_the_replacement`, so parallel
// tests cannot perturb its constructor-count assertions.
static FIRST_ONE_CALLS: AtomicUsize = AtomicUsize::new(0);
static FIRST_TWO_CALLS: AtomicUsize = AtomicUsize::new(0);

fn build_first_one() -> Cache {
    FIRST_ONE_CALLS.fetch_add(1, Ordering::SeqCst);
    Cache(1)
}

fn build_first_two() -> Cache {
    FIRST_TWO_CALLS.fetch_add(1, Ordering::SeqCst);
    Cache(2)
}

fn build_db() -> Db {
    Db
}

const CACHE_ID: ServiceIdentity<Cache> = ServiceIdentity::new("cache");
const DB_ID: ServiceIdentity<Db> = ServiceIdentity::new("db");

fn cache_descriptor(invocation: fn() -> Cache) -> ServiceDescriptor<Cache, fn() -> Cache> {
    ServiceDescriptor::generated(
        CACHE_ID,
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        &[],
        invocation,
    )
}

fn db_descriptor() -> ServiceDescriptor<Db, fn() -> Db> {
    ServiceDescriptor::generated(
        DB_ID,
        ServiceLifetime::Singleton,
        ConstructorMode::Sync,
        &[],
        build_db as fn() -> Db,
    )
}

fn cache_with_bindings(
    invocation: fn() -> Cache,
    bindings: &'static [GeneratedBinding],
) -> ServiceDescriptor<Cache, fn() -> Cache> {
    cache_descriptor(invocation).with_generated_bindings(bindings)
}

fn erase_dummy() -> Box<dyn Any + Send + Sync> {
    Box::new(())
}

const READER_BINDING: GeneratedBinding =
    generated_binding("reader", "cache", TypeId::of::<u8>(), erase_dummy);
const READER_BINDINGS: &[GeneratedBinding] = &[READER_BINDING];
const DUPLICATE_READER_BINDINGS: &[GeneratedBinding] = &[READER_BINDING, READER_BINDING];
const SELF_VIEW_BINDING: GeneratedBinding =
    generated_binding("cache", "cache", TypeId::of::<u8>(), erase_dummy);
const SELF_VIEW_BINDINGS: &[GeneratedBinding] = &[SELF_VIEW_BINDING];
const DB_VIEW_BINDING: GeneratedBinding =
    generated_binding("db", "cache", TypeId::of::<u8>(), erase_dummy);
const DB_VIEW_BINDINGS: &[GeneratedBinding] = &[DB_VIEW_BINDING];

#[test]
fn replacement_before_freeze_resolves_only_the_replacement() {
    let mut services = Services::new();
    services
        .register(cache_descriptor(build_first_one))
        .unwrap();
    services.register(db_descriptor()).unwrap();

    services.replace(cache_descriptor(build_first_two)).unwrap();

    let registry = services.freeze();
    assert_eq!(registry.len(), 2);
    assert_eq!(
        registry
            .resolve_transient::<Cache, fn() -> Cache>(CACHE_ID)
            .unwrap()
            .0,
        2,
        "only the replacement descriptor resolves"
    );
    assert_eq!(
        FIRST_ONE_CALLS.load(Ordering::SeqCst),
        0,
        "replaced ctor never ran"
    );
    assert_eq!(FIRST_TWO_CALLS.load(Ordering::SeqCst), 1);
}

#[test]
fn missing_key_replacement_is_rejected_and_leaves_the_registry_unchanged() {
    let original = cache_descriptor(build_one);
    let mut services = Services::new();
    services.register(original).unwrap();

    let missing: ServiceDescriptor<Db, fn() -> Db> = ServiceDescriptor::generated(
        ServiceIdentity::<Db>::new("missing"),
        ServiceLifetime::Singleton,
        ConstructorMode::Sync,
        &[],
        build_db as fn() -> Db,
    );
    assert_eq!(
        services.replace(missing),
        Err(ServiceRegistrationError::Missing { name: "missing" })
    );
    assert_eq!(services.len(), 1);
    assert!(!services.contains("missing"));

    let registry = services.freeze();
    assert_eq!(
        registry.descriptor::<Cache, fn() -> Cache>(CACHE_ID),
        Some(&original),
        "the original registration survives a rejected replacement"
    );
    assert_eq!(
        registry
            .resolve_transient::<Cache, fn() -> Cache>(CACHE_ID)
            .unwrap()
            .0,
        1
    );
}

#[test]
fn non_generated_replacement_is_rejected_and_leaves_the_registry_unchanged() {
    let original = cache_descriptor(build_one);
    let mut services = Services::new();
    services.register(original).unwrap();

    let manual = ServiceDescriptor::new(
        CACHE_ID,
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        &[],
        build_two as fn() -> Cache,
    );
    assert_eq!(
        services.replace(manual),
        Err(ServiceRegistrationError::NotGenerated { name: "cache" })
    );

    let registry = services.freeze();
    assert_eq!(
        registry.descriptor::<Cache, fn() -> Cache>(CACHE_ID),
        Some(&original)
    );
}

#[test]
fn replacement_clashing_with_another_key_is_rejected_and_atomic() {
    let original = cache_with_bindings(build_one, READER_BINDINGS);
    let mut services = Services::new();
    services.register(original).unwrap();
    services.register(db_descriptor()).unwrap();
    assert_eq!(services.len(), 3);

    let clashing = cache_with_bindings(build_two, DB_VIEW_BINDINGS);
    assert_eq!(
        services.replace(clashing),
        Err(ServiceRegistrationError::Duplicate { name: "db" })
    );
    assert_eq!(services.len(), 3);
    assert!(services.contains("reader"));

    let registry = services.freeze();
    assert_eq!(
        registry.descriptor::<Cache, fn() -> Cache>(CACHE_ID),
        Some(&original),
        "a rejected replacement leaves the original registration in place"
    );
    assert_eq!(
        registry
            .resolve_transient::<Cache, fn() -> Cache>(CACHE_ID)
            .unwrap()
            .0,
        1
    );
}

#[test]
fn register_reports_the_first_duplicate_in_candidate_order() {
    const DB_SELF_BINDING: GeneratedBinding =
        generated_binding("db", "db", TypeId::of::<u8>(), erase_dummy);
    const CACHE_VIEW_BINDING: GeneratedBinding =
        generated_binding("cache", "db", TypeId::of::<u8>(), erase_dummy);

    let mut services = Services::new();
    services.register(cache_descriptor(build_one)).unwrap();

    // Candidate keys in order: "db", "cache" (already registered), "db"
    // (repeated within the candidate). The already-registered name is
    // reported, because it fails first in declaration order.
    let clashing = db_descriptor().with_generated_bindings(&[CACHE_VIEW_BINDING, DB_SELF_BINDING]);
    assert_eq!(
        services.register(clashing),
        Err(ServiceRegistrationError::Duplicate { name: "cache" })
    );
    assert!(
        !services.contains("db"),
        "a rejected registration is atomic"
    );

    // Candidate keys "db", "db": the within-candidate repeat is reported.
    let self_duplicated = db_descriptor().with_generated_bindings(&[DB_SELF_BINDING]);
    assert_eq!(
        services.register(self_duplicated),
        Err(ServiceRegistrationError::Duplicate { name: "db" })
    );
    assert!(!services.contains("db"));
    assert_eq!(services.freeze().len(), 1);
}

#[test]
fn duplicate_keys_within_the_replacement_candidate_are_rejected_and_atomic() {
    // Two bindings reusing the old declaration's binding name.
    let mut services = Services::new();
    services
        .register(cache_with_bindings(build_one, READER_BINDINGS))
        .unwrap();
    let duplicated = cache_with_bindings(build_two, DUPLICATE_READER_BINDINGS);
    assert_eq!(
        services.replace(duplicated),
        Err(ServiceRegistrationError::Duplicate { name: "reader" })
    );
    assert_eq!(services.len(), 2);
    assert_eq!(
        services
            .freeze()
            .resolve_transient::<Cache, fn() -> Cache>(CACHE_ID)
            .unwrap()
            .0,
        1,
        "the original registration stays resolvable"
    );

    // A binding reusing the candidate's own concrete name.
    let mut services = Services::new();
    services
        .register(cache_with_bindings(build_one, READER_BINDINGS))
        .unwrap();
    let self_clashing = cache_with_bindings(build_two, SELF_VIEW_BINDINGS);
    assert_eq!(
        services.replace(self_clashing),
        Err(ServiceRegistrationError::Duplicate { name: "cache" })
    );
    assert_eq!(services.len(), 2);
    assert_eq!(
        services
            .freeze()
            .resolve_transient::<Cache, fn() -> Cache>(CACHE_ID)
            .unwrap()
            .0,
        1
    );
}

#[test]
fn a_binding_key_is_not_a_replacement_target() {
    let original = cache_with_bindings(build_one, READER_BINDINGS);
    let mut services = Services::new();
    services.register(original).unwrap();

    let by_binding: ServiceDescriptor<Cache, fn() -> Cache> = ServiceDescriptor::generated(
        ServiceIdentity::<Cache>::new("reader"),
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        &[],
        build_two as fn() -> Cache,
    );
    let err = services.replace(by_binding).unwrap_err();
    assert_eq!(
        err,
        ServiceRegistrationError::Binding { name: "reader" },
        "replace the concrete key, not its trait view"
    );
    assert_eq!(
        format!("{err}"),
        "service 'reader' is a generated trait binding, not a concrete service"
    );
    assert_eq!(services.len(), 2);
    assert!(services.contains("cache"));
    assert!(services.contains("reader"));

    let registry = services.freeze();
    assert_eq!(
        registry.descriptor::<Cache, fn() -> Cache>(CACHE_ID),
        Some(&original)
    );
    assert_eq!(
        registry
            .resolve_transient::<Cache, fn() -> Cache>(CACHE_ID)
            .unwrap()
            .0,
        1
    );
}

#[test]
fn replacement_removes_stale_bindings_and_can_add_new_ones() {
    // Dropping the bindings drops their keys; no stale view survives.
    let mut services = Services::new();
    services
        .register(cache_with_bindings(build_one, READER_BINDINGS))
        .unwrap();
    services.replace(cache_descriptor(build_two)).unwrap();
    assert_eq!(services.len(), 1);
    assert!(services.contains("cache"));
    assert!(!services.contains("reader"));
    assert_eq!(
        services
            .freeze()
            .resolve_transient::<Cache, fn() -> Cache>(CACHE_ID)
            .unwrap()
            .0,
        2
    );

    // A replacement may publish bindings the old declaration did not have.
    let mut services = Services::new();
    services.register(cache_descriptor(build_one)).unwrap();
    services
        .replace(cache_with_bindings(build_two, READER_BINDINGS))
        .unwrap();
    assert_eq!(services.len(), 2);
    assert!(services.contains("reader"));
}

#[test]
fn duplicate_registration_stays_rejected_after_a_replacement() {
    let mut services = Services::new();
    services.register(cache_descriptor(build_one)).unwrap();
    services.replace(cache_descriptor(build_two)).unwrap();

    assert_eq!(
        services.register(cache_descriptor(build_one)),
        Err(ServiceRegistrationError::Duplicate { name: "cache" })
    );
    assert_eq!(
        services
            .freeze()
            .resolve_transient::<Cache, fn() -> Cache>(CACHE_ID)
            .unwrap()
            .0,
        2,
        "the replacement, not the rejected duplicate, resolves"
    );
}
