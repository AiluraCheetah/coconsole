//! Erased resolution shares the typed cache without naming an invocation shape.

use std::{
    any::Any,
    error::Error,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use coconsole_container::{
    ConstructorMode, ErasedInvokeError, FrozenServices, ResolveError, ServiceDescriptor,
    ServiceIdentity, ServiceLifetime, Services, TypedInvokeError,
};

static TRANSIENT_BUILDS: AtomicUsize = AtomicUsize::new(0);
static SINGLETON_BUILDS: AtomicUsize = AtomicUsize::new(0);

struct Local(u32);
struct Shared(u32);

fn build_transient() -> Local {
    Local(TRANSIENT_BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + 1)
}

fn erase_transient(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    Ok(Box::new(build_transient()))
}

fn build_shared() -> Shared {
    SINGLETON_BUILDS.fetch_add(1, Ordering::SeqCst);
    // Widen the race window so concurrent erased resolutions overlap.
    std::thread::sleep(std::time::Duration::from_millis(5));
    Shared(9)
}

fn erase_shared(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    Ok(Box::new(build_shared()))
}

const TRANSIENT_ID: ServiceIdentity<Local> = ServiceIdentity::new("erased_transient");
const SHARED_ID: ServiceIdentity<Shared> = ServiceIdentity::new("erased_shared");
const MANUAL_ID: ServiceIdentity<Local> = ServiceIdentity::new("manual_only");

fn registry() -> FrozenServices {
    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                TRANSIENT_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                &[],
                build_transient as fn() -> Local,
            )
            .with_erased_invoker(erase_transient),
        )
        .unwrap();
    services
        .register(
            ServiceDescriptor::generated(
                SHARED_ID,
                ServiceLifetime::Singleton,
                ConstructorMode::Sync,
                &[],
                build_shared as fn() -> Shared,
            )
            .with_erased_invoker(erase_shared),
        )
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            MANUAL_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_transient as fn() -> Local,
        ))
        .unwrap();
    services.freeze()
}

#[test]
fn erased_transient_constructs_each_time_and_singleton_shares_the_typed_cache() {
    TRANSIENT_BUILDS.store(0, Ordering::SeqCst);
    SINGLETON_BUILDS.store(0, Ordering::SeqCst);
    let registry = registry();

    let first = registry.resolve_transient_erased(TRANSIENT_ID).unwrap();
    let second = registry.resolve_transient_erased(TRANSIENT_ID).unwrap();
    assert_eq!((first.0, second.0), (1, 2));

    let handles: Vec<Arc<Shared>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| registry.resolve_singleton_erased(SHARED_ID).unwrap()))
            .collect();
        workers.into_iter().map(|w| w.join().unwrap()).collect()
    });
    assert_eq!(SINGLETON_BUILDS.load(Ordering::SeqCst), 1);
    assert!(handles.iter().all(|h| Arc::ptr_eq(h, &handles[0])));
    assert_eq!(handles[0].0, 9);

    let typed = registry
        .resolve_singleton::<Shared, fn() -> Shared>(SHARED_ID)
        .unwrap();
    assert!(Arc::ptr_eq(&typed, &handles[0]));
    assert_eq!(SINGLETON_BUILDS.load(Ordering::SeqCst), 1);
}

static RETRY_BUILDS: AtomicUsize = AtomicUsize::new(0);
static PANIC_BUILDS: AtomicUsize = AtomicUsize::new(0);

/// Deterministic owner/waiter rendezvous for the recovery tests.
///
/// The build owner blocks until the test signals that a waiter thread is
/// entering resolution, so the waiter reaches the singleton wait path while
/// the owner is still building; releasing the owner then proves the blocked
/// waiter wakes and obtains the recovered instance. No sleeps.
struct Gate {
    state: Mutex<GateState>,
    changed: Condvar,
}

#[derive(Clone, Copy)]
struct GateState {
    owner_blocked: bool,
    waiter_ready: bool,
    released: bool,
}

impl Gate {
    const fn new() -> Self {
        Self {
            state: Mutex::new(GateState {
                owner_blocked: false,
                waiter_ready: false,
                released: false,
            }),
            changed: Condvar::new(),
        }
    }

    fn reset(&self) {
        *self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = GateState {
            owner_blocked: false,
            waiter_ready: false,
            released: false,
        };
    }

    fn owner_block(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.owner_blocked = true;
        self.changed.notify_all();
        while !state.released {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    fn wait_owner_blocked(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        while !state.owner_blocked {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    fn waiter_ready(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.waiter_ready = true;
        self.changed.notify_all();
    }

    fn wait_waiter_ready(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        while !state.waiter_ready {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    fn release(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.released = true;
        self.changed.notify_all();
    }
}

static GATE: Gate = Gate::new();

struct SharedRetry;
struct SharedPanic;

fn build_retry_typed() -> SharedRetry {
    SharedRetry
}

fn erase_retry(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    let attempt = RETRY_BUILDS.fetch_add(1, Ordering::SeqCst) + 1;
    if attempt == 1 {
        GATE.owner_block();
        Err(ErasedInvokeError::Constructor(Box::new(
            "first-fails".to_owned(),
        )))
    } else {
        Ok(Box::new(SharedRetry))
    }
}

fn build_panic_typed() -> SharedPanic {
    SharedPanic
}

fn erase_panicking(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    if PANIC_BUILDS.fetch_add(1, Ordering::SeqCst) == 0 {
        GATE.owner_block();
        panic!("first-panics");
    }
    Ok(Box::new(SharedPanic))
}

fn erase_string_failure(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    Err(ErasedInvokeError::Constructor(Box::new(
        "kaput-42".to_owned(),
    )))
}

const RETRY_ID: ServiceIdentity<SharedRetry> = ServiceIdentity::new("erased_retry");
const PANIC_ID: ServiceIdentity<SharedPanic> = ServiceIdentity::new("erased_panic");
const STRING_FAILURE_ID: ServiceIdentity<Local> = ServiceIdentity::new("erased_string_failure");

#[test]
fn erased_singleton_retries_after_owner_failure_and_panic() {
    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                RETRY_ID,
                ServiceLifetime::Singleton,
                ConstructorMode::Sync,
                &[],
                build_retry_typed as fn() -> SharedRetry,
            )
            .with_erased_invoker(erase_retry),
        )
        .unwrap();
    services
        .register(
            ServiceDescriptor::generated(
                PANIC_ID,
                ServiceLifetime::Singleton,
                ConstructorMode::Sync,
                &[],
                build_panic_typed as fn() -> SharedPanic,
            )
            .with_erased_invoker(erase_panicking),
        )
        .unwrap();
    let registry = services.freeze();

    // The owner blocks until the waiter is entering resolution, then fails;
    // the blocked waiter wakes, retries, and obtains the shared instance.
    GATE.reset();
    let results: Vec<_> = std::thread::scope(|scope| {
        let owner = scope.spawn(|| registry.resolve_singleton_erased(RETRY_ID));
        GATE.wait_owner_blocked();
        let waiter = scope.spawn(|| {
            GATE.waiter_ready();
            registry.resolve_singleton_erased(RETRY_ID)
        });
        GATE.wait_waiter_ready();
        GATE.release();
        vec![owner.join().unwrap(), waiter.join().unwrap()]
    });
    assert_eq!(RETRY_BUILDS.load(Ordering::SeqCst), 2);
    assert!(results[0].is_err());
    let shared: Vec<&Arc<SharedRetry>> = results.iter().filter_map(|r| r.as_ref().ok()).collect();
    assert_eq!(shared.len(), 1);
    assert!(Arc::ptr_eq(
        shared[0],
        results[1].as_ref().expect("waiter recovered")
    ));
    let typed = registry
        .resolve_singleton::<SharedRetry, fn() -> SharedRetry>(RETRY_ID)
        .unwrap();
    assert!(Arc::ptr_eq(&typed, shared[0]));

    // A panicking owner is not cached; the blocked waiter wakes, retries,
    // and the typed path shares the recovered instance.
    GATE.reset();
    let (owner_panicked, recovered) = std::thread::scope(|scope| {
        let owner = scope.spawn(|| registry.resolve_singleton_erased(PANIC_ID));
        GATE.wait_owner_blocked();
        let waiter = scope.spawn(|| {
            GATE.waiter_ready();
            registry.resolve_singleton_erased(PANIC_ID)
        });
        GATE.wait_waiter_ready();
        GATE.release();
        (
            owner.join().is_err(),
            waiter.join().unwrap().expect("waiter recovered"),
        )
    });
    assert!(owner_panicked);
    assert_eq!(PANIC_BUILDS.load(Ordering::SeqCst), 2);
    let typed = registry
        .resolve_singleton::<SharedPanic, fn() -> SharedPanic>(PANIC_ID)
        .unwrap();
    assert!(Arc::ptr_eq(&typed, &recovered));
}

#[test]
fn erased_string_failure_payload_keeps_its_message() {
    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                STRING_FAILURE_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                &[],
                build_transient as fn() -> Local,
            )
            .with_erased_invoker(erase_string_failure),
        )
        .unwrap();
    let registry = services.freeze();
    let error = registry
        .resolve_transient_erased(STRING_FAILURE_ID)
        .err()
        .unwrap();
    assert!(format!("{error}").contains("kaput-42"), "{error}");
    // A plain string payload is the documented message-only fallback: it has
    // no underlying source to preserve.
    let ResolveError::Constructor(erased) = error else {
        panic!("string payload must surface as a constructor failure");
    };
    assert!(
        erased.source().is_none(),
        "string payload carries no source"
    );
}

#[derive(Debug)]
struct RootCause;

impl core::fmt::Display for RootCause {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("root cause")
    }
}

impl Error for RootCause {}

#[derive(Debug)]
struct OuterError(RootCause);

impl core::fmt::Display for OuterError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("outer failure")
    }
}

impl Error for OuterError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.0)
    }
}

fn erase_boxed_failure(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    let boxed: Box<dyn Error + Send + Sync> = Box::new(OuterError(RootCause));
    Err(ErasedInvokeError::Constructor(Box::new(boxed)))
}

const BOXED_FAILURE_ID: ServiceIdentity<Local> = ServiceIdentity::new("erased_boxed_failure");

fn erase_plain_box_failure(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    let boxed: Box<dyn Error> = Box::new(OuterError(RootCause));
    Err(ErasedInvokeError::Constructor(Box::new(boxed)))
}

fn erase_outer_string_failure(
    _services: &FrozenServices,
) -> Result<Box<dyn Any>, ErasedInvokeError> {
    Err(ErasedInvokeError::Constructor(Box::new(
        "outer failure".to_owned(),
    )))
}

const PLAIN_BOX_FAILURE_ID: ServiceIdentity<Local> =
    ServiceIdentity::new("erased_plain_box_failure");
const STRING_OUTER_FAILURE_ID: ServiceIdentity<Local> =
    ServiceIdentity::new("erased_string_outer_failure");

#[test]
fn erased_boxed_error_payload_preserves_its_source_chain() {
    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                BOXED_FAILURE_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                &[],
                build_transient as fn() -> Local,
            )
            .with_erased_invoker(erase_boxed_failure),
        )
        .unwrap();
    services
        .register(
            ServiceDescriptor::generated(
                PLAIN_BOX_FAILURE_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                &[],
                build_transient as fn() -> Local,
            )
            .with_erased_invoker(erase_plain_box_failure),
        )
        .unwrap();
    services
        .register(
            ServiceDescriptor::generated(
                STRING_OUTER_FAILURE_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                &[],
                build_transient as fn() -> Local,
            )
            .with_erased_invoker(erase_outer_string_failure),
        )
        .unwrap();
    let registry = services.freeze();

    let error = registry
        .resolve_transient_erased(BOXED_FAILURE_ID)
        .err()
        .unwrap();
    let ResolveError::Constructor(erased) = &error else {
        panic!("boxed payload must surface as a constructor failure, got {error:?}");
    };
    assert_eq!(format!("{erased}"), "outer failure");
    let outer = erased
        .source()
        .and_then(|cause| cause.downcast_ref::<OuterError>())
        .expect("the original error remains inspectable as the erased source");
    assert!(
        outer
            .source()
            .is_some_and(|root| format!("{root}") == "root cause"),
        "the nested source chain must survive erasure"
    );

    // Equality is by message plus source chain: a second resolution of
    // the same failure compares equal, while a message-only payload
    // with the same text (no source) does not.
    let again = registry
        .resolve_transient_erased(BOXED_FAILURE_ID)
        .err()
        .unwrap();
    assert_eq!(again, error);
    let string_outer = registry
        .resolve_transient_erased(STRING_OUTER_FAILURE_ID)
        .err()
        .unwrap();
    let ResolveError::Constructor(string_erased) = &string_outer else {
        panic!("string payload must surface as a constructor failure");
    };
    assert_eq!(format!("{string_erased}"), format!("{erased}"));
    assert_ne!(string_erased, erased);

    // A boxed error without the `Send + Sync` markers is the documented
    // message-only fallback: same message, no source.
    let plain = registry
        .resolve_transient_erased(PLAIN_BOX_FAILURE_ID)
        .err()
        .unwrap();
    let ResolveError::Constructor(plain_erased) = &plain else {
        panic!("plain boxed payload must surface as a constructor failure");
    };
    assert_eq!(format!("{plain_erased}"), "outer failure");
    assert!(
        plain_erased.source().is_none(),
        "non-Send+Sync boxed payloads carry no erased source"
    );
    assert_ne!(plain_erased, erased);
}

struct SharedManualSingleton;

fn build_manual_shared() -> SharedManualSingleton {
    SharedManualSingleton
}

const MANUAL_SHARED_ID: ServiceIdentity<SharedManualSingleton> =
    ServiceIdentity::new("manual_shared");

#[test]
fn erased_singleton_without_invoker_is_unsupported_even_when_cached() {
    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            MANUAL_SHARED_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_manual_shared as fn() -> SharedManualSingleton,
        ))
        .unwrap();
    let registry = services.freeze();

    // Populate the shared cache through the typed path first.
    let typed = registry
        .resolve_singleton::<SharedManualSingleton, fn() -> SharedManualSingleton>(MANUAL_SHARED_ID)
        .unwrap();
    assert!(Arc::ptr_eq(
        &typed,
        &registry
            .resolve_singleton::<SharedManualSingleton, fn() -> SharedManualSingleton>(
                MANUAL_SHARED_ID,
            )
            .unwrap()
    ));

    // Erased resolution still reports unsupported instead of serving the
    // warm cache slot.
    assert!(matches!(
        registry.resolve_singleton_erased(MANUAL_SHARED_ID),
        Err(ResolveError::TypeMismatch {
            name: "manual_shared"
        })
    ));
}

#[test]
fn erased_optional_and_manual_descriptors_keep_typed_semantics() {
    let registry = registry();

    let absent: ServiceIdentity<Local> = ServiceIdentity::new("erased_absent");
    assert!(
        registry
            .resolve_optional_transient_erased(absent)
            .unwrap()
            .is_none()
    );
    assert!(matches!(
        registry.resolve_transient_erased(absent),
        Err(ResolveError::Missing {
            name: "erased_absent"
        })
    ));

    // A descriptor without an erased invoker is a type mismatch erased-side,
    // while the typed path keeps working unchanged.
    assert!(matches!(
        registry.resolve_transient_erased(MANUAL_ID),
        Err(ResolveError::TypeMismatch {
            name: "manual_only"
        })
    ));
    assert!(
        registry
            .resolve_optional_singleton_erased::<Shared>(ServiceIdentity::new("erased_none"))
            .unwrap()
            .is_none()
    );
}

#[test]
fn erased_invoke_error_debug_names_every_variant() {
    assert_eq!(
        format!("{:?}", ErasedInvokeError::Unsupported),
        "Unsupported"
    );
    assert_eq!(
        format!("{:?}", ErasedInvokeError::Dependency(Box::new(1u32))),
        "Dependency(..)"
    );
    assert_eq!(
        format!("{:?}", ErasedInvokeError::Constructor(Box::new(1u32))),
        "Constructor(..)"
    );
}

#[test]
fn typed_invoke_error_display_and_source() {
    let constructor = TypedInvokeError::Constructor(std::io::Error::other("boom"));
    assert_eq!(format!("{constructor}"), "boom");
    let source = constructor.source().expect("constructor source");
    assert_eq!(format!("{source}"), "boom");

    let dependency = TypedInvokeError::<std::io::Error>::Dependency(
        "dep",
        ResolveError::Missing { name: "dep" },
    );
    assert!(format!("{dependency}").contains("dep"));
    assert!(dependency.source().is_some());
}
