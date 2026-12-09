//! Async resolution mirrors the erased and typed sync contracts without
//! blocking the polling executor or hiding a `block_on` bridge.

use std::{
    any::Any,
    convert::Infallible,
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Poll, Waker},
};

use coconsole_container::{
    ConstructorMode, ErasedAsyncFuture, ErasedAsyncServiceInvoker, ErasedInvokeError,
    FrozenServices, ResolveError, ServiceDescriptor, ServiceIdentity, ServiceLifetime, Services,
    TypedAsyncServiceInvoker, TypedInvokeError, TypedServiceInvoker, erase_dependency_error,
};

#[derive(Debug)]
struct Local(u32);
#[derive(Debug)]
struct Shared(u32);

static TRANSIENT_BUILDS: AtomicUsize = AtomicUsize::new(0);

fn next_transient() -> Local {
    Local(TRANSIENT_BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + 1)
}

fn build_async_transient() -> Pin<Box<dyn Future<Output = Local> + Send>> {
    Box::pin(async { next_transient() })
}

fn erase_async_transient<'a>(_services: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
    Box::pin(async move { Ok(Box::new(next_transient()) as Box<dyn Any>) })
}

fn erase_sync_transient(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    Ok(Box::new(next_transient()) as Box<dyn Any>)
}

fn build_sync_transient() -> Local {
    next_transient()
}

/// A gate whose future never blocks the polling thread.
struct AsyncGate {
    open: Mutex<bool>,
    waker: Mutex<Option<Waker>>,
}

impl AsyncGate {
    fn wait(&self) -> impl Future<Output = ()> + '_ {
        std::future::poll_fn(|cx| {
            if *self.open.lock().unwrap() {
                Poll::Ready(())
            } else {
                *self.waker.lock().unwrap() = Some(cx.waker().clone());
                Poll::Pending
            }
        })
    }

    fn open(&self) {
        *self.open.lock().unwrap() = true;
        if let Some(waker) = self.waker.lock().unwrap().take() {
            waker.wake();
        }
    }
}

/// The gated tests share one gate; run them one at a time.
static GATE_SERIAL: Mutex<()> = Mutex::new(());
/// Tests that reset and assert on `TRANSIENT_BUILDS` must not interleave.
static COUNTER_SERIAL: Mutex<()> = Mutex::new(());
static GATED_BUILDS: AtomicUsize = AtomicUsize::new(0);
static GATE: AsyncGate = AsyncGate {
    open: Mutex::new(false),
    waker: Mutex::new(None),
};

fn erase_gated_singleton<'a>(_services: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
    Box::pin(async move {
        GATED_BUILDS.fetch_add(1, Ordering::SeqCst);
        GATE.wait().await;
        Ok(Box::new(Shared(9)) as Box<dyn Any>)
    })
}

fn build_gated() -> Pin<Box<dyn Future<Output = Shared> + Send>> {
    Box::pin(async {
        GATE.wait().await;
        Shared(9)
    })
}

const ASYNC_TRANSIENT_ID: ServiceIdentity<Local> = ServiceIdentity::new("async_transient");
const SYNC_TRANSIENT_ID: ServiceIdentity<Local> = ServiceIdentity::new("sync_transient");
const GATED_ID: ServiceIdentity<Shared> = ServiceIdentity::new("async_gated_singleton");

fn registry() -> FrozenServices {
    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                ASYNC_TRANSIENT_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Async,
                &[],
                build_async_transient as fn() -> Pin<Box<dyn Future<Output = Local> + Send>>,
            )
            .with_erased_async_invoker(erase_async_transient as ErasedAsyncServiceInvoker),
        )
        .unwrap();
    services
        .register(
            ServiceDescriptor::generated(
                SYNC_TRANSIENT_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                &[],
                build_sync_transient as fn() -> Local,
            )
            .with_erased_invoker(erase_sync_transient),
        )
        .unwrap();
    services
        .register(
            ServiceDescriptor::generated(
                GATED_ID,
                ServiceLifetime::Singleton,
                ConstructorMode::Async,
                &[],
                build_gated as fn() -> Pin<Box<dyn Future<Output = Shared> + Send>>,
            )
            .with_erased_async_invoker(erase_gated_singleton as ErasedAsyncServiceInvoker),
        )
        .unwrap();
    services.freeze()
}

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = Box::pin(future);
    loop {
        match future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

fn poll<F: Future>(future: &mut Pin<Box<F>>) -> Poll<F::Output> {
    future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
}

#[test]
fn erased_async_transient_constructs_each_time() {
    let _serial = COUNTER_SERIAL.lock().unwrap();
    TRANSIENT_BUILDS.store(0, Ordering::SeqCst);
    let registry = registry();

    let first = block_on(registry.resolve_transient_erased_async(ASYNC_TRANSIENT_ID)).unwrap();
    let second = block_on(registry.resolve_transient_erased_async(ASYNC_TRANSIENT_ID)).unwrap();
    assert_eq!((first.0, second.0), (1, 2));
}

#[test]
fn erased_async_resolution_accepts_sync_services() {
    let _serial = COUNTER_SERIAL.lock().unwrap();
    TRANSIENT_BUILDS.store(0, Ordering::SeqCst);
    let registry = registry();

    let value = block_on(registry.resolve_transient_erased_async(SYNC_TRANSIENT_ID)).unwrap();
    assert_eq!(value.0, 1);
}

#[test]
fn sync_resolution_still_rejects_async_services() {
    let registry = registry();

    let error = registry
        .resolve_transient_erased(ASYNC_TRANSIENT_ID)
        .unwrap_err();
    assert!(matches!(
        error,
        ResolveError::ModeMismatch {
            name: "async_transient",
            found: ConstructorMode::Async
        }
    ));
}

#[test]
fn erased_async_singleton_waiters_poll_without_blocking_and_share() {
    let _serial = GATE_SERIAL.lock().unwrap();
    *GATE.open.lock().unwrap() = false;
    GATED_BUILDS.store(0, Ordering::SeqCst);
    let registry = registry();

    let mut owner = Box::pin(registry.resolve_singleton_erased_async(GATED_ID));
    assert!(matches!(poll(&mut owner), Poll::Pending));
    assert_eq!(GATED_BUILDS.load(Ordering::SeqCst), 1);

    // The waiter poll returns Pending instead of blocking this thread.
    let mut waiter = Box::pin(registry.resolve_singleton_erased_async(GATED_ID));
    assert!(matches!(poll(&mut waiter), Poll::Pending));
    assert_eq!(GATED_BUILDS.load(Ordering::SeqCst), 1);

    GATE.open();
    let owner_value: Arc<Shared> = match poll(&mut owner) {
        Poll::Ready(Ok(value)) => value,
        other => panic!(
            "owner should complete, got pending={}",
            matches!(other, Poll::Pending)
        ),
    };
    let waiter_value: Arc<Shared> = match poll(&mut waiter) {
        Poll::Ready(Ok(value)) => value,
        other => panic!(
            "waiter should complete, got pending={}",
            matches!(other, Poll::Pending)
        ),
    };
    assert!(Arc::ptr_eq(&owner_value, &waiter_value));
    assert_eq!(owner_value.0, 9);
    assert_eq!(GATED_BUILDS.load(Ordering::SeqCst), 1);
}

#[test]
fn dropping_a_waiter_cancels_only_that_waiter() {
    let _serial = GATE_SERIAL.lock().unwrap();
    *GATE.open.lock().unwrap() = false;
    GATED_BUILDS.store(0, Ordering::SeqCst);
    let registry = registry();

    let mut owner = Box::pin(registry.resolve_singleton_erased_async(GATED_ID));
    assert!(matches!(poll(&mut owner), Poll::Pending));
    let mut waiter = Box::pin(registry.resolve_singleton_erased_async(GATED_ID));
    assert!(matches!(poll(&mut waiter), Poll::Pending));
    drop(waiter);

    GATE.open();
    assert!(matches!(poll(&mut owner), Poll::Ready(Ok(_))));
    let cached = block_on(registry.resolve_singleton_erased_async(GATED_ID)).unwrap();
    assert_eq!(cached.0, 9);
    assert_eq!(GATED_BUILDS.load(Ordering::SeqCst), 1);
}

#[test]
fn dropping_the_owner_releases_the_lease_for_a_retry() {
    let _serial = GATE_SERIAL.lock().unwrap();
    *GATE.open.lock().unwrap() = false;
    GATED_BUILDS.store(0, Ordering::SeqCst);
    let registry = registry();

    let mut owner = Box::pin(registry.resolve_singleton_erased_async(GATED_ID));
    assert!(matches!(poll(&mut owner), Poll::Pending));
    assert_eq!(GATED_BUILDS.load(Ordering::SeqCst), 1);
    drop(owner);

    GATE.open();
    let retried = block_on(registry.resolve_singleton_erased_async(GATED_ID)).unwrap();
    assert_eq!(retried.0, 9);
    assert_eq!(GATED_BUILDS.load(Ordering::SeqCst), 2);
}

const MISSING_ID: ServiceIdentity<Local> = ServiceIdentity::new("async_missing");
const FAILING_ID: ServiceIdentity<Local> = ServiceIdentity::new("async_failing");

fn erase_failing<'a>(_services: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
    Box::pin(async move {
        Err(ErasedInvokeError::Constructor(
            Box::new(std::io::Error::other("async constructor refused")) as Box<dyn Any>,
        ))
    })
}

fn build_failing() -> Pin<Box<dyn Future<Output = Local> + Send>> {
    Box::pin(async { Local(0) })
}

const ASYNC_WITHOUT_ASYNC_INVOKER_ID: ServiceIdentity<Local> =
    ServiceIdentity::new("async_without_async_invoker");

static FORBIDDEN_SYNC_CALLS: AtomicUsize = AtomicUsize::new(0);

fn erase_forbidden_sync(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    FORBIDDEN_SYNC_CALLS.fetch_add(1, Ordering::SeqCst);
    panic!("forbidden synchronous invoker must not run on the async path");
}

#[test]
fn async_mode_without_an_async_invoker_reports_a_mode_mismatch() {
    // A descriptor that declares async construction but carries only the
    // synchronous erased invoker must not run it: that would silently switch
    // execution modes. The async path reports the mismatch instead.
    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                ASYNC_WITHOUT_ASYNC_INVOKER_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Async,
                &[],
                build_async_transient as fn() -> Pin<Box<dyn Future<Output = Local> + Send>>,
            )
            .with_erased_invoker(erase_forbidden_sync),
        )
        .unwrap();
    let registry = services.freeze();

    FORBIDDEN_SYNC_CALLS.store(0, Ordering::SeqCst);
    let error = block_on(registry.resolve_transient_erased_async(ASYNC_WITHOUT_ASYNC_INVOKER_ID))
        .unwrap_err();
    assert!(matches!(
        error,
        ResolveError::ModeMismatch {
            name: "async_without_async_invoker",
            found: ConstructorMode::Async
        }
    ));
    assert_eq!(
        FORBIDDEN_SYNC_CALLS.load(Ordering::SeqCst),
        0,
        "the synchronous invoker must never be called"
    );
}

#[test]
fn optional_async_resolution_maps_only_absence_to_none() {
    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                FAILING_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Async,
                &[],
                build_failing as fn() -> Pin<Box<dyn Future<Output = Local> + Send>>,
            )
            .with_erased_async_invoker(erase_failing as ErasedAsyncServiceInvoker),
        )
        .unwrap();
    let registry = services.freeze();

    let missing = block_on(registry.resolve_optional_transient_erased_async(MISSING_ID)).unwrap();
    assert!(missing.is_none());

    let failing =
        block_on(registry.resolve_optional_transient_erased_async(FAILING_ID)).unwrap_err();
    assert!(
        matches!(failing, ResolveError::Constructor(_)),
        "registered failures stay errors: {failing}"
    );
}

#[test]
fn typed_async_transient_resolves_through_its_invoker() {
    fn build_typed<'a>(
        _services: &'a FrozenServices,
    ) -> Pin<Box<dyn Future<Output = Result<Local, TypedInvokeError<Infallible>>> + Send + 'a>>
    {
        Box::pin(async move { Ok(Local(7)) })
    }

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            ASYNC_TRANSIENT_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Async,
            &[],
            TypedAsyncServiceInvoker::<Local, Infallible>(build_typed),
        ))
        .unwrap();
    let registry = services.freeze();

    let value = block_on(
        registry.resolve_transient_async::<Local, TypedAsyncServiceInvoker<Local, Infallible>>(
            ASYNC_TRANSIENT_ID,
        ),
    )
    .unwrap();
    assert_eq!(value.0, 7);
}

const CHAINED_ID: ServiceIdentity<Shared> = ServiceIdentity::new("async_chained");

fn erase_chained<'a>(services: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
    Box::pin(async move {
        let dependency = services
            .resolve_transient_erased_async(ASYNC_TRANSIENT_ID)
            .await
            .map_err(|error| {
                ErasedInvokeError::Dependency(erase_dependency_error("local", error))
            })?;
        Ok(Box::new(Shared(dependency.0)) as Box<dyn Any>)
    })
}

fn build_chained() -> Pin<Box<dyn Future<Output = Shared> + Send>> {
    Box::pin(async { Shared(0) })
}

#[test]
fn async_services_resolve_async_dependencies_transitively() {
    let _serial = COUNTER_SERIAL.lock().unwrap();
    TRANSIENT_BUILDS.store(0, Ordering::SeqCst);
    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                ASYNC_TRANSIENT_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Async,
                &[],
                build_async_transient as fn() -> Pin<Box<dyn Future<Output = Local> + Send>>,
            )
            .with_erased_async_invoker(erase_async_transient as ErasedAsyncServiceInvoker),
        )
        .unwrap();
    const DEPS: &[coconsole_container::DependencyRequest] =
        &[coconsole_container::DependencyRequest::required_typed(
            ASYNC_TRANSIENT_ID.as_ref(),
            std::any::TypeId::of::<Local>(),
            coconsole_container::DependencyOwnership::Owned,
        )];
    services
        .register(
            ServiceDescriptor::generated(
                CHAINED_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Async,
                DEPS,
                build_chained as fn() -> Pin<Box<dyn Future<Output = Shared> + Send>>,
            )
            .with_erased_async_invoker(erase_chained as ErasedAsyncServiceInvoker),
        )
        .unwrap();
    let registry = services.freeze();

    let value = block_on(registry.resolve_transient_erased_async(CHAINED_ID)).unwrap();
    assert_eq!(value.0, 1);
}

#[derive(Debug)]
struct RcError(std::rc::Rc<()>);

#[test]
fn async_singleton_accepts_non_send_constructor_error_from_fn_pointer() {
    fn build() -> Result<Local, RcError> {
        Ok(Local(11))
    }
    fn build_err() -> Result<Local, RcError> {
        Err(RcError(std::rc::Rc::new(())))
    }

    const ID: ServiceIdentity<Local> = ServiceIdentity::new("async_non_send_error");
    const ERR_ID: ServiceIdentity<Local> = ServiceIdentity::new("async_non_send_error_failure");
    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Async,
            &[],
            build as fn() -> Result<Local, RcError>,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            ERR_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Async,
            &[],
            build_err as fn() -> Result<Local, RcError>,
        ))
        .unwrap();
    let registry = services.freeze();

    let value =
        block_on(registry.resolve_singleton_async::<Local, fn() -> Result<Local, RcError>>(ID))
            .unwrap();
    assert_eq!(value.0, 11);

    let failure =
        block_on(registry.resolve_transient_async::<Local, fn() -> Result<Local, RcError>>(ERR_ID))
            .unwrap_err();
    let ResolveError::Constructor(RcError(rc)) = failure else {
        panic!("expected the constructor error, got {failure:?}");
    };
    assert_eq!(std::rc::Rc::strong_count(&rc), 1);
}

fn invoke_one(_services: &FrozenServices) -> Result<u32, TypedInvokeError<std::io::Error>> {
    Ok(1)
}

fn invoke_two(_services: &FrozenServices) -> Result<u32, TypedInvokeError<std::io::Error>> {
    Ok(2)
}

#[test]
fn typed_invokers_compare_by_function_identity_and_debug() {
    let a = TypedServiceInvoker::<u32, std::io::Error>(invoke_one);
    let a2 = TypedServiceInvoker::<u32, std::io::Error>(invoke_one);
    let b = TypedServiceInvoker::<u32, std::io::Error>(invoke_two);
    assert_eq!(a, a2);
    assert_ne!(a, b);
    assert!(format!("{a:?}").contains("TypedServiceInvoker"), "{a:?}");

    fn invoke_async_one<'a>(
        _services: &'a FrozenServices,
    ) -> Pin<Box<dyn Future<Output = Result<u32, TypedInvokeError<std::io::Error>>> + Send + 'a>>
    {
        Box::pin(async move { Ok(1) })
    }
    fn invoke_async_two<'a>(
        _services: &'a FrozenServices,
    ) -> Pin<Box<dyn Future<Output = Result<u32, TypedInvokeError<std::io::Error>>> + Send + 'a>>
    {
        Box::pin(async move { Ok(2) })
    }
    let x = TypedAsyncServiceInvoker::<u32, std::io::Error>(invoke_async_one);
    let x2 = TypedAsyncServiceInvoker::<u32, std::io::Error>(invoke_async_one);
    let y = TypedAsyncServiceInvoker::<u32, std::io::Error>(invoke_async_two);
    assert_eq!(x, x2);
    assert_ne!(x, y);
    assert!(format!("{x:?}").contains("TypedAsyncServiceInvoker"));
}
