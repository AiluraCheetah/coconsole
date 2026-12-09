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
fn run_string(
    commands: &coconsole::CommandSet,
    registry: Option<&coconsole::FrozenServices>,
    args: &[&str],
) -> Result<String, coconsole::__internal::CommandError> {
    let outcome = execute_nested("tool", commands, &[], registry, None, None, args)?;
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected returned value")
    };
    Ok(*value.downcast::<String>().unwrap())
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

#[test]
fn sync_handler_direct_async_rejected_before_any_construction() {
    mod declarations {
        use coconsole::service;
        use std::sync::atomic::{AtomicUsize, Ordering};
        pub static ASYNC_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub static SYNC_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub struct Standalone(pub u32);
        pub struct Leaf(pub u32);
        #[service]
        pub fn standalone() -> Standalone {
            SYNC_BUILDS.fetch_add(1, Ordering::SeqCst);
            Standalone(2)
        }
        #[service]
        pub async fn leaf() -> Leaf {
            ASYNC_BUILDS.fetch_add(1, Ordering::SeqCst);
            Leaf(1)
        }
    }
    static HANDLER_CALLS: AtomicUsize = AtomicUsize::new(0);
    #[command]
    fn direct_show(standalone: declarations::Standalone, leaf: declarations::Leaf) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        (standalone.0 + leaf.0).to_string()
    }

    let mut services = Services::new();
    services
        .register(declarations::standalone::SERVICE)
        .unwrap();
    services.register(declarations::leaf::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|c| {
        c.register(direct_show::COMMAND);
    })
    .unwrap();

    let err = execute_nested(
        "tool",
        &commands,
        &[],
        Some(&registry),
        None,
        None,
        ["tool", "direct-show"],
    )
    .unwrap_err();
    assert_eq!(err.exit_code(), 1, "direct async exit");
    assert!(
        err.message().contains("direct_show -> leaf"),
        "direct async diagnostics identify handler and path: {}",
        err.message()
    );
    assert_eq!(
        declarations::SYNC_BUILDS.load(Ordering::SeqCst),
        0,
        "sync param listed first must not be constructed"
    );
    assert_eq!(
        declarations::ASYNC_BUILDS.load(Ordering::SeqCst),
        0,
        "async leaf must not be constructed"
    );
    assert_eq!(
        HANDLER_CALLS.load(Ordering::SeqCst),
        0,
        "handler must not run"
    );
}

#[test]
fn sync_handler_transitive_async_identifies_handler_and_path() {
    mod declarations {
        use coconsole::service;
        use std::sync::atomic::{AtomicUsize, Ordering};
        pub static ASYNC_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub static SYNC_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub static STANDALONE_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub struct Standalone(pub u32);
        pub struct Leaf(pub u32);
        pub struct Mid(pub u32);
        #[service]
        pub fn standalone() -> Standalone {
            STANDALONE_BUILDS.fetch_add(1, Ordering::SeqCst);
            Standalone(2)
        }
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
    fn transitive_show(standalone: declarations::Standalone, mid: declarations::Mid) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        (standalone.0 + mid.0).to_string()
    }

    let mut services = Services::new();
    services
        .register(declarations::standalone::SERVICE)
        .unwrap();
    services.register(declarations::leaf::SERVICE).unwrap();
    services.register(declarations::mid::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|c| {
        c.register(transitive_show::COMMAND);
    })
    .unwrap();

    let err = execute_nested(
        "tool",
        &commands,
        &[],
        Some(&registry),
        None,
        None,
        ["tool", "transitive-show"],
    )
    .unwrap_err();
    assert_eq!(err.exit_code(), 1, "transitive async exit");
    assert!(
        err.message().contains("transitive_show -> mid -> leaf"),
        "transitive diagnostics identify handler and path: {}",
        err.message()
    );
    assert_eq!(
        declarations::STANDALONE_BUILDS.load(Ordering::SeqCst),
        0,
        "independent sync param must not be constructed"
    );
    assert_eq!(
        declarations::SYNC_BUILDS.load(Ordering::SeqCst),
        0,
        "sync mid must not be constructed"
    );
    assert_eq!(
        declarations::ASYNC_BUILDS.load(Ordering::SeqCst),
        0,
        "async leaf must not be constructed"
    );
    assert_eq!(
        HANDLER_CALLS.load(Ordering::SeqCst),
        0,
        "handler must not run"
    );
}

#[test]
fn sync_handler_shared_valid_graph_accepted() {
    mod declarations {
        use coconsole::service;
        pub struct Shared(pub u32);
        pub struct A(pub u32);
        pub struct B(pub u32);
        #[service]
        pub fn shared() -> Shared {
            Shared(1)
        }
        #[service]
        pub fn a(shared: Shared) -> A {
            A(shared.0 + 1)
        }
        #[service]
        pub fn b(shared: Shared) -> B {
            B(shared.0 + 10)
        }
    }
    static HANDLER_CALLS: AtomicUsize = AtomicUsize::new(0);
    #[command]
    fn diamond_show(a: declarations::A, b: declarations::B) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        (a.0 + b.0).to_string()
    }

    let mut services = Services::new();
    services.register(declarations::shared::SERVICE).unwrap();
    services.register(declarations::a::SERVICE).unwrap();
    services.register(declarations::b::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|c| {
        c.register(diamond_show::COMMAND);
    })
    .unwrap();

    let outcome = execute_nested(
        "tool",
        &commands,
        &[],
        Some(&registry),
        None,
        None,
        ["tool", "diamond-show"],
    )
    .unwrap();
    let SyncOutcome::Returned(v) = outcome else {
        panic!("diamond returned")
    };
    assert_eq!(*v.downcast::<String>().unwrap(), "13");
    assert_eq!(
        HANDLER_CALLS.load(Ordering::SeqCst),
        1,
        "valid shared sync graph runs the handler once"
    );
}

#[test]
fn sync_handler_cycle_rejected_without_construction() {
    mod declarations {
        use coconsole::service;
        use std::sync::atomic::{AtomicUsize, Ordering};
        pub static A_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub static B_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub struct A(pub u32);
        pub struct B(pub u32);
        #[service]
        pub fn a(b: B) -> A {
            A_BUILDS.fetch_add(1, Ordering::SeqCst);
            A(b.0)
        }
        #[service]
        pub fn b(a: A) -> B {
            B_BUILDS.fetch_add(1, Ordering::SeqCst);
            B(a.0)
        }
    }
    static HANDLER_CALLS: AtomicUsize = AtomicUsize::new(0);
    #[command]
    fn cycle_show(a: declarations::A) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        a.0.to_string()
    }

    let mut services = Services::new();
    services.register(declarations::a::SERVICE).unwrap();
    services.register(declarations::b::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|c| {
        c.register(cycle_show::COMMAND);
    })
    .unwrap();

    let err = execute_nested(
        "tool",
        &commands,
        &[],
        Some(&registry),
        None,
        None,
        ["tool", "cycle-show"],
    )
    .unwrap_err();
    assert_eq!(err.exit_code(), 1, "cycle exit");
    assert!(
        err.message().contains("dependency cycle: a -> b -> a"),
        "cycle diagnostics report the cycle path: {}",
        err.message()
    );
    assert_eq!(
        declarations::A_BUILDS.load(Ordering::SeqCst),
        0,
        "cyclic service a must not be constructed"
    );
    assert_eq!(
        declarations::B_BUILDS.load(Ordering::SeqCst),
        0,
        "cyclic service b must not be constructed"
    );
    assert_eq!(
        HANDLER_CALLS.load(Ordering::SeqCst),
        0,
        "handler must not run"
    );
}

#[test]
fn async_handler_valid_transitive_graph_accepted() {
    mod declarations {
        use coconsole::service;
        pub struct Standalone(pub u32);
        pub struct Leaf(pub u32);
        pub struct AMid(pub u32);
        #[service]
        pub fn standalone() -> Standalone {
            Standalone(2)
        }
        #[service]
        pub async fn leaf() -> Leaf {
            Leaf(1)
        }
        #[service]
        pub async fn amid(leaf: Leaf) -> AMid {
            AMid(leaf.0 + 10)
        }
    }
    #[command]
    async fn async_show(standalone: declarations::Standalone, amid: declarations::AMid) -> String {
        (standalone.0 + amid.0).to_string()
    }

    let mut services = Services::new();
    services
        .register(declarations::standalone::SERVICE)
        .unwrap();
    services.register(declarations::leaf::SERVICE).unwrap();
    services.register(declarations::amid::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|c| {
        c.register(async_show::COMMAND);
    })
    .unwrap();

    let outcome = block_on(execute_nested_async(
        "tool",
        &commands,
        &[],
        Some(&registry),
        None,
        None,
        ["tool", "async-show"],
    ))
    .unwrap();
    let SyncOutcome::Returned(v) = outcome else {
        panic!("async returned")
    };
    assert_eq!(*v.downcast::<String>().unwrap(), "13");
}

// Independent-verifier probes adopted as regressions for handler-rooted
// validation: optional shapes, no registry, shared/trait bindings, and
// deterministic diamond attribution.

#[test]
fn optional_present_async_rejected_before_construction() {
    mod declarations {
        use coconsole::service;
        use std::sync::atomic::{AtomicUsize, Ordering};
        pub static BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub struct Slow(pub u32);
        #[service]
        pub async fn slow() -> Slow {
            BUILDS.fetch_add(1, Ordering::SeqCst);
            Slow(1)
        }
    }
    #[command]
    fn opt_present(slow: Option<declarations::Slow>) -> String {
        slow.map_or_else(|| "none".to_owned(), |s| s.0.to_string())
    }
    let mut services = Services::new();
    services.register(declarations::slow::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|c| {
        c.register(opt_present::COMMAND);
    })
    .unwrap();
    let err = run_string(&commands, Some(&registry), &["tool", "opt-present"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(
        err.message().contains(
            "synchronous dependency chain is incompatible with async: opt_present -> slow"
        ),
        "optional present-async: {}",
        err.message()
    );
    assert_eq!(declarations::BUILDS.load(Ordering::SeqCst), 0);
}

#[test]
fn optional_absent_unregistered_is_none() {
    mod declarations {
        use coconsole::service;
        pub struct Slow(#[allow(dead_code)] pub u32);
        #[service]
        pub async fn slow() -> Slow {
            Slow(1)
        }
    }
    #[command]
    fn opt_absent(absent_slow: Option<declarations::Slow>) -> String {
        format!("{}", absent_slow.is_none())
    }
    let commands = Commands::compose(|c| {
        c.register(opt_absent::COMMAND);
    })
    .unwrap();
    let mut services = Services::new();
    services.register(declarations::slow::SERVICE).unwrap();
    let registry = services.freeze();
    assert_eq!(
        run_string(&commands, Some(&registry), &["tool", "opt-absent"]).unwrap(),
        "true"
    );
    assert_eq!(
        run_string(&commands, None, &["tool", "opt-absent"]).unwrap(),
        "true"
    );
}

#[test]
fn async_singleton_arc_rejected_before_construction() {
    mod declarations {
        use coconsole::singleton;
        use std::sync::atomic::{AtomicUsize, Ordering};
        pub static BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub struct SharedSlow(pub u32);
        #[singleton]
        pub async fn shared_slow() -> SharedSlow {
            BUILDS.fetch_add(1, Ordering::SeqCst);
            SharedSlow(1)
        }
    }
    #[command]
    fn arc_show(shared_slow: Arc<declarations::SharedSlow>) -> String {
        shared_slow.0.to_string()
    }
    let mut services = Services::new();
    services
        .register(declarations::shared_slow::SERVICE)
        .unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|c| {
        c.register(arc_show::COMMAND);
    })
    .unwrap();
    let err = run_string(&commands, Some(&registry), &["tool", "arc-show"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(
        err.message()
            .contains("incompatible with async: arc_show -> shared_slow"),
        "async singleton: {}",
        err.message()
    );
    assert_eq!(declarations::BUILDS.load(Ordering::SeqCst), 0);
}

#[test]
fn async_trait_binding_rejected_with_handler_path() {
    mod declarations {
        use coconsole::singleton;
        pub trait View {
            fn value(&self) -> u32;
        }
        pub struct Bound(pub u32);
        impl View for Bound {
            fn value(&self) -> u32 {
                self.0
            }
        }
        #[singleton(bind(view = dyn View + Send + Sync))]
        pub async fn bound() -> Bound {
            Bound(3)
        }
    }
    #[command]
    fn binding_show(view: Arc<dyn declarations::View + Send + Sync>) -> String {
        view.value().to_string()
    }
    let mut services = Services::new();
    services.register(declarations::bound::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|c| {
        c.register(binding_show::COMMAND);
    })
    .unwrap();
    let err = run_string(&commands, Some(&registry), &["tool", "binding-show"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(
        err.message()
            .contains("incompatible with async: binding_show -> view"),
        "async binding: {}",
        err.message()
    );
}

#[test]
fn sync_trait_binding_accepted() {
    mod declarations {
        use coconsole::singleton;
        pub trait View {
            fn value(&self) -> u32;
        }
        pub struct Owner(pub u32);
        impl View for Owner {
            fn value(&self) -> u32 {
                self.0
            }
        }
        #[singleton(bind(view = dyn View))]
        pub fn owner() -> Owner {
            Owner(7)
        }
    }
    #[command]
    fn view_ok(view: Arc<dyn declarations::View>) -> String {
        view.value().to_string()
    }
    let mut services = Services::new();
    services.register(declarations::owner::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|c| {
        c.register(view_ok::COMMAND);
    })
    .unwrap();
    assert_eq!(
        run_string(&commands, Some(&registry), &["tool", "view-ok"]).unwrap(),
        "7"
    );
}

#[test]
fn no_registry_required_keeps_missing_registry_error() {
    mod declarations {
        use coconsole::service;
        pub struct Fast(pub u32);
        #[service]
        pub fn fast() -> Fast {
            Fast(2)
        }
    }
    #[command]
    fn needs(fast: declarations::Fast) -> String {
        fast.0.to_string()
    }
    let commands = Commands::compose(|c| {
        c.register(needs::COMMAND);
    })
    .unwrap();
    let mut services = Services::new();
    services.register(declarations::fast::SERVICE).unwrap();
    let _registry = services.freeze();
    let err = run_string(&commands, None, &["tool", "needs"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert_eq!(
        err.message(),
        "command requires service 'fast' but the application supplied no frozen service registry"
    );
}

#[test]
fn diamond_deterministic_first_param_path() {
    mod declarations {
        use coconsole::service;
        pub struct Shared(pub u32);
        pub struct A(pub u32);
        pub struct B(pub u32);
        #[service]
        pub async fn shared() -> Shared {
            Shared(1)
        }
        #[service]
        pub fn a(shared: Shared) -> A {
            A(shared.0)
        }
        #[service]
        pub fn b(shared: Shared) -> B {
            B(shared.0)
        }
    }
    #[command]
    fn diamond_show(b: declarations::B, a: declarations::A) -> String {
        (a.0 + b.0).to_string()
    }
    let mut services = Services::new();
    services.register(declarations::shared::SERVICE).unwrap();
    services.register(declarations::a::SERVICE).unwrap();
    services.register(declarations::b::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|c| {
        c.register(diamond_show::COMMAND);
    })
    .unwrap();
    let err = run_string(&commands, Some(&registry), &["tool", "diamond-show"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(
        err.message()
            .contains("incompatible with async: diamond_show -> b -> shared"),
        "diamond: {}",
        err.message()
    );
}

#[test]
fn unrelated_invalid_chain_keeps_global_path() {
    mod declarations {
        use coconsole::service;
        pub struct Leaf(pub u32);
        pub struct Mid(#[allow(dead_code)] pub u32);
        pub struct Fast(pub u32);
        #[service]
        pub async fn leaf() -> Leaf {
            Leaf(1)
        }
        #[service]
        pub fn mid(leaf: Leaf) -> Mid {
            Mid(leaf.0)
        }
        #[service]
        pub fn fast() -> Fast {
            Fast(2)
        }
    }
    #[command]
    fn plain_fast(fast: declarations::Fast) -> String {
        fast.0.to_string()
    }
    let mut services = Services::new();
    services.register(declarations::leaf::SERVICE).unwrap();
    services.register(declarations::mid::SERVICE).unwrap();
    services.register(declarations::fast::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|c| {
        c.register(plain_fast::COMMAND);
    })
    .unwrap();
    let err = run_string(&commands, Some(&registry), &["tool", "plain-fast"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(
        err.message()
            .contains("incompatible with async: mid -> leaf"),
        "global path preserved: {}",
        err.message()
    );
    assert!(!err.message().contains("plain_fast"), "{}", err.message());
}
