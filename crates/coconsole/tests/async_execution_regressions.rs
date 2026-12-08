//! Regression probes for async cancellation and sync-path rejection.
use coconsole::{
    __internal::{SyncOutcome, execute_nested, execute_nested_async},
    Commands, Services, command,
};
use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Poll, Waker},
};

fn poll<F: Future>(f: &mut Pin<Box<F>>) -> Poll<F::Output> {
    f.as_mut().poll(&mut Context::from_waker(Waker::noop()))
}
fn block_on<F: Future>(future: F) -> F::Output {
    let mut f = Box::pin(future);
    loop {
        match poll(&mut f) {
            Poll::Ready(o) => return o,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

#[test]
fn drop_execution_releases_gated_singleton_lease() {
    mod declarations {
        use coconsole::singleton;
        use std::{
            future::Future,
            pin::Pin,
            sync::{
                Mutex,
                atomic::{AtomicUsize, Ordering},
            },
            task::{Poll, Waker},
        };
        pub static BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub struct Gate {
            open: Mutex<bool>,
            waker: Mutex<Option<Waker>>,
        }
        impl Gate {
            pub fn wait(&self) -> impl Future<Output = ()> + '_ {
                std::future::poll_fn(|cx| {
                    if *self.open.lock().unwrap() {
                        Poll::Ready(())
                    } else {
                        *self.waker.lock().unwrap() = Some(cx.waker().clone());
                        Poll::Pending
                    }
                })
            }
            pub fn open(&self) {
                *self.open.lock().unwrap() = true;
                if let Some(w) = self.waker.lock().unwrap().take() {
                    w.wake();
                }
            }
        }
        pub static GATE: Gate = Gate {
            open: Mutex::new(false),
            waker: Mutex::new(None),
        };
        pub struct Shared(pub u32);
        #[singleton]
        pub async fn shared() -> Shared {
            BUILDS.fetch_add(1, Ordering::SeqCst);
            GATE.wait().await;
            Shared(9)
        }
        #[allow(dead_code)]
        fn _pin(_: Pin<Box<dyn Future<Output = ()> + Send>>) {}
    }
    #[command]
    async fn show(shared: Arc<declarations::Shared>) -> String {
        shared.0.to_string()
    }

    let mut services = Services::new();
    services.register(declarations::shared::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|c| {
        c.register(show::COMMAND);
    })
    .unwrap();

    let mut exec = Box::pin(execute_nested_async(
        "tool",
        &commands,
        &[],
        Some(&registry),
        None,
        ["tool", "show"],
    ));
    assert!(
        matches!(poll(&mut exec), Poll::Pending),
        "P10 execution pending on gated singleton"
    );
    assert_eq!(
        declarations::BUILDS.load(Ordering::SeqCst),
        1,
        "P10 build started"
    );
    drop(exec);
    declarations::GATE.open();
    let outcome = block_on(execute_nested_async(
        "tool",
        &commands,
        &[],
        Some(&registry),
        None,
        ["tool", "show"],
    ))
    .unwrap();
    let SyncOutcome::Returned(v) = outcome else {
        panic!("P10 returned")
    };
    assert_eq!(
        *v.downcast::<String>().unwrap(),
        "9",
        "P10 retry after drop succeeds"
    );
    assert_eq!(
        declarations::BUILDS.load(Ordering::SeqCst),
        2,
        "P10 lease released on execution drop -> rebuild"
    );
}

#[test]
fn sync_transitive_async_rejected_on_both_paths() {
    mod declarations {
        use coconsole::service;
        use std::sync::atomic::{AtomicUsize, Ordering};
        pub static ASYNC_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub static SYNC_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub struct Leaf(pub u32);
        pub struct Mid(pub u32);
        #[service]
        pub async fn leaf() -> Leaf {
            ASYNC_BUILDS.fetch_add(1, Ordering::SeqCst);
            Leaf(1)
        }
        #[service]
        pub fn mid(leaf: Leaf) -> Mid {
            SYNC_BUILDS.fetch_add(1, Ordering::SeqCst);
            Mid(leaf.0)
        }
    }
    static HANDLER_CALLS: AtomicUsize = AtomicUsize::new(0);
    #[command]
    fn show_sync(mid: declarations::Mid) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        mid.0.to_string()
    }
    #[command]
    async fn show_async(mid: declarations::Mid) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        mid.0.to_string()
    }

    let mut services = Services::new();
    services.register(declarations::leaf::SERVICE).unwrap();
    services.register(declarations::mid::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|c| {
        c.register(show_sync::COMMAND);
        c.register(show_async::COMMAND);
    })
    .unwrap();

    let err = execute_nested(
        "tool",
        &commands,
        &[],
        Some(&registry),
        None,
        ["tool", "show-sync"],
    )
    .unwrap_err();
    assert_eq!(err.exit_code(), 1, "P8 sync exit");
    assert!(
        err.message()
            .contains("synchronous dependency chain is incompatible with async"),
        "P8 sync msg: {}",
        err.message()
    );
    assert_eq!(
        declarations::ASYNC_BUILDS.load(Ordering::SeqCst),
        0,
        "P8 async leaf not built (sync path)"
    );
    assert_eq!(
        declarations::SYNC_BUILDS.load(Ordering::SeqCst),
        0,
        "P8 sync mid not built (sync path)"
    );
    assert_eq!(
        HANDLER_CALLS.load(Ordering::SeqCst),
        0,
        "P8 handler not run (sync path)"
    );

    let err = block_on(execute_nested_async(
        "tool",
        &commands,
        &[],
        Some(&registry),
        None,
        ["tool", "show-async"],
    ))
    .unwrap_err();
    assert_eq!(err.exit_code(), 1, "P8 async exit");
    assert!(
        err.message()
            .contains("synchronous dependency chain is incompatible with async"),
        "P8 async msg: {}",
        err.message()
    );
    assert_eq!(
        declarations::ASYNC_BUILDS.load(Ordering::SeqCst),
        0,
        "P8 async leaf not built (async path via sync mid)"
    );
    assert_eq!(
        HANDLER_CALLS.load(Ordering::SeqCst),
        0,
        "P8 handler not run (async path)"
    );
}

#[test]
fn sync_service_with_non_send_dependency_still_compiles_and_resolves() {
    mod declarations {
        use coconsole::service;
        use std::rc::Rc;

        pub struct Leaf(pub u32);
        pub struct Other(pub u32);
        pub struct Holder(pub u32);

        #[service]
        pub fn leaf() -> Rc<Leaf> {
            Rc::new(Leaf(4))
        }

        #[service]
        pub fn other() -> Other {
            Other(2)
        }

        #[service]
        pub fn holder(leaf: Rc<Leaf>, other: Other) -> Holder {
            Holder(leaf.0 + other.0)
        }
    }
    let mut services = Services::new();
    services.register(declarations::leaf::SERVICE).unwrap();
    services.register(declarations::other::SERVICE).unwrap();
    services.register(declarations::holder::SERVICE).unwrap();
    let registry = services.freeze();

    let synced = registry
        .resolve_transient_erased(declarations::holder::SERVICE.identity())
        .unwrap();
    assert_eq!(synced.0, 6);
    let awaited =
        block_on(registry.resolve_transient_erased_async(declarations::holder::SERVICE.identity()))
            .unwrap();
    assert_eq!(
        awaited.0, 6,
        "async erased path falls back to the sync invoker"
    );
}
