//! Representative typed fixture for service descriptor metadata (issue #128).
//!
//! This fixture proves the descriptor contract compiles and can be inspected
//! without executing constructor code.

use std::any::{Any, TypeId};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash as _, Hasher as _};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole_container::{
    ConstructorMode, DependencyKind, DependencyOwnership, DependencyRequest, ErasedAsyncFuture,
    ErasedAsyncServiceInvoker, ErasedInvokeError, FrozenServices, GeneratedBinding,
    ServiceDescriptor, ServiceDescriptorMetadata, ServiceIdentity, ServiceIdentityRef,
    ServiceLifetime, erase_binding_none, generated_binding,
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

const NO_DEPS: &[DependencyRequest] = &[];

const ONE_DEP: &[DependencyRequest] = &[DependencyRequest::required_typed(
    ServiceIdentityRef::new("db"),
    TypeId::of::<u32>(),
    DependencyOwnership::Owned,
)];

fn build_one() -> u32 {
    1
}

fn build_two() -> u32 {
    2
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

fn erase_one(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    Ok(Box::new(1u32))
}

fn erase_one_async<'a>(_services: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
    Box::pin(async move { Ok(Box::new(1u32) as Box<dyn Any>) })
}

#[test]
fn service_identity_eq_hash_and_debug_use_the_name() {
    let a = ServiceIdentity::<u32>::new("svc");
    let b = ServiceIdentity::<u32>::new("svc");
    let other = ServiceIdentity::<u32>::new("other");

    assert_eq!(a, b);
    assert_ne!(a, other);

    let hash_of = |identity: &ServiceIdentity<u32>| {
        let mut hasher = DefaultHasher::new();
        identity.hash(&mut hasher);
        hasher.finish()
    };
    assert_eq!(hash_of(&a), hash_of(&b));
    assert_ne!(hash_of(&a), hash_of(&other));

    let debug = format!("{a:?}");
    assert!(debug.contains("ServiceIdentity"), "{debug}");
    assert!(debug.contains("svc"), "{debug}");
}

#[test]
fn descriptor_eq_compares_every_field() {
    let base = descriptor(
        "svc",
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        NO_DEPS,
        build_one,
        true,
    );
    assert_eq!(
        base,
        descriptor(
            "svc",
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            NO_DEPS,
            build_one,
            true,
        )
    );
    assert_ne!(
        base,
        descriptor(
            "other",
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            NO_DEPS,
            build_one,
            true,
        )
    );
    assert_ne!(
        base,
        descriptor(
            "svc",
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            NO_DEPS,
            build_one,
            true,
        )
    );
    assert_ne!(
        base,
        descriptor(
            "svc",
            ServiceLifetime::Transient,
            ConstructorMode::Async,
            NO_DEPS,
            build_one,
            true,
        )
    );
    assert_ne!(
        base,
        descriptor(
            "svc",
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            ONE_DEP,
            build_one,
            true,
        )
    );
    assert_ne!(
        base,
        descriptor(
            "svc",
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            NO_DEPS,
            build_two,
            true,
        )
    );
    assert_ne!(
        base,
        descriptor(
            "svc",
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            NO_DEPS,
            build_one,
            false,
        )
    );

    let binding = generated_binding("reader", "svc", TypeId::of::<u32>(), erase_binding_none);
    let bindings: &'static [GeneratedBinding] = Box::leak(Box::new([binding]));
    assert_ne!(
        base,
        descriptor(
            "svc",
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            NO_DEPS,
            build_one,
            true,
        )
        .with_generated_bindings(bindings)
    );
}

#[test]
fn descriptor_debug_and_metadata_accessors_are_exact() {
    let generated = descriptor(
        "svc",
        ServiceLifetime::Singleton,
        ConstructorMode::Sync,
        ONE_DEP,
        build_one,
        true,
    );
    let debug = format!("{generated:?}");
    assert!(debug.contains("ServiceDescriptor"), "{debug}");
    assert!(debug.contains("svc"), "{debug}");
    assert!(generated.generated());
    assert_eq!(generated.dependencies(), ONE_DEP);
    assert_eq!(generated.lifetime(), ServiceLifetime::Singleton);
    assert_eq!(generated.constructor_mode(), ConstructorMode::Sync);

    let manual = descriptor(
        "svc",
        ServiceLifetime::Singleton,
        ConstructorMode::Sync,
        ONE_DEP,
        build_one,
        false,
    );
    assert!(!manual.generated());
}

#[test]
fn descriptor_supports_erased_invokers_iff_attached() {
    let plain = descriptor(
        "svc",
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        NO_DEPS,
        build_one,
        true,
    );
    assert!(!plain.supports_erased_invoker());
    assert!(!plain.supports_erased_async_invoker());

    let erased = plain.with_erased_invoker(erase_one);
    assert!(erased.supports_erased_invoker());
    assert!(!erased.supports_erased_async_invoker());

    let erased_async =
        plain.with_erased_async_invoker(erase_one_async as ErasedAsyncServiceInvoker);
    assert!(!erased_async.supports_erased_invoker());
    assert!(erased_async.supports_erased_async_invoker());
}
