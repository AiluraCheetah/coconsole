//! Generated async handlers run through the async path; the sync path keeps
//! rejecting async-only work instead of polling or blocking.

use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Poll, Waker},
};

use coconsole::{
    __internal::{
        CommandError, CommandResult, SyncOutcome, execute_nested, execute_nested_async,
        execute_root_async,
    },
    Application, Commands, Services, command,
};
use coconsole_test_support::{complete, complete_immediately};

fn poll<F: Future>(future: &mut Pin<Box<F>>) -> Poll<F::Output> {
    future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
}

#[test]
fn async_root_completes_through_the_async_path() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    async fn greet(#[arg] name: String) -> String {
        CALLS.fetch_add(1, Ordering::SeqCst);
        format!("Hello, {name}!")
    }

    let app = Application::new("tool").root(greet::COMMAND).unwrap();

    // Help is display-only on the async path too: nothing is polled.
    let outcome = complete(execute_root_async(&app, None, ["tool", "--help"])).unwrap();
    assert!(matches!(outcome, SyncOutcome::Display(text) if text.contains("tool")));
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);

    let outcome = complete(execute_root_async(&app, None, ["tool", "World"])).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "Hello, World!");
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

#[test]
fn async_handler_resolves_async_and_sync_dependencies() {
    mod declarations {
        use coconsole::service;

        pub struct Depot(pub u32);
        pub struct Base(pub u32);

        #[service]
        pub async fn depot() -> Depot {
            Depot(40)
        }

        #[service]
        pub fn base() -> Base {
            Base(2)
        }
    }

    #[command]
    async fn total(depot: declarations::Depot, base: declarations::Base) -> String {
        (depot.0 + base.0).to_string()
    }

    let mut services = Services::new();
    services.register(declarations::depot::SERVICE).unwrap();
    services.register(declarations::base::SERVICE).unwrap();

    let app = Application::new("tool")
        .services(services.freeze())
        .root(total::COMMAND)
        .unwrap();
    let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "42");
}

#[test]
fn async_singleton_dependency_is_shared_across_executions() {
    mod declarations {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use coconsole::singleton;

        pub static BUILDS: AtomicUsize = AtomicUsize::new(0);

        pub struct Shared(pub u32);

        #[singleton]
        pub async fn shared() -> Shared {
            let build = BUILDS.fetch_add(1, Ordering::SeqCst) + 1;
            Shared(build as u32)
        }
    }

    #[command]
    async fn show(shared: Arc<declarations::Shared>) -> String {
        shared.0.to_string()
    }

    let mut services = Services::new();
    services.register(declarations::shared::SERVICE).unwrap();
    let registry = services.freeze();

    let commands = Commands::compose(|commands| {
        commands.register(show::COMMAND);
    })
    .unwrap();

    for _ in 0..2 {
        let outcome = complete(execute_nested_async(
            "tool",
            &commands,
            &[],
            Some(&registry),
            None,
            None,
            ["tool", "show"],
        ))
        .unwrap();
        let SyncOutcome::Returned(value) = outcome else {
            panic!("expected native handler result")
        };
        assert_eq!(*value.downcast::<String>().unwrap(), "1");
    }
    assert_eq!(declarations::BUILDS.load(Ordering::SeqCst), 1);
}

#[test]
fn sync_leaf_runs_on_the_async_path() {
    #[command]
    fn plain() -> String {
        "plain".to_owned()
    }

    let commands = Commands::compose(|commands| {
        commands.register(plain::COMMAND);
    })
    .unwrap();

    let outcome = complete(execute_nested_async(
        "tool",
        &commands,
        &[],
        None,
        None,
        None,
        ["tool", "plain"],
    ))
    .unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "plain");
}

#[test]
fn async_handler_error_is_returned_as_the_command_result() {
    #[command]
    async fn failing() -> CommandResult<String> {
        Err(CommandError::invalid_usage("definitely nope"))
    }

    let app = Application::new("tool").root(failing::COMMAND).unwrap();
    let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    let result = *value.downcast::<CommandResult<String>>().unwrap();
    assert_eq!(result.unwrap_err().exit_code(), 2);
}

#[test]
fn async_dependency_failure_prevents_the_handler() {
    mod declarations {
        use std::fmt;

        use coconsole::service;

        pub struct Depot;

        #[derive(Debug)]
        pub struct Refused;

        impl fmt::Display for Refused {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("depot refused")
            }
        }

        impl std::error::Error for Refused {}

        #[service]
        pub async fn depot() -> Result<Depot, Refused> {
            Err(Refused)
        }
    }

    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    async fn total(depot: declarations::Depot) -> String {
        let _ = depot;
        CALLS.fetch_add(1, Ordering::SeqCst);
        "ran".to_owned()
    }

    let mut services = Services::new();
    services.register(declarations::depot::SERVICE).unwrap();

    let app = Application::new("tool")
        .services(services.freeze())
        .root(total::COMMAND)
        .unwrap();
    let err = complete(execute_root_async(&app, None, ["tool"])).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(err.message().contains("depot refused"), "{err}");
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
}

#[test]
fn dropping_the_execution_future_cancels_the_handler() {
    static STARTED: AtomicUsize = AtomicUsize::new(0);
    static DROPPED: AtomicUsize = AtomicUsize::new(0);

    struct ScopeGuard;
    impl Drop for ScopeGuard {
        fn drop(&mut self) {
            DROPPED.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[command]
    async fn hang() -> String {
        STARTED.fetch_add(1, Ordering::SeqCst);
        let _guard = ScopeGuard;
        std::future::pending::<()>().await;
        "unreachable".to_owned()
    }

    let commands = Commands::compose(|commands| {
        commands.register(hang::COMMAND);
    })
    .unwrap();

    let mut execution = Box::pin(execute_nested_async(
        "tool",
        &commands,
        &[],
        None,
        None,
        None,
        ["tool", "hang"],
    ));
    assert!(matches!(poll(&mut execution), Poll::Pending));
    assert_eq!(STARTED.load(Ordering::SeqCst), 1);
    assert_eq!(DROPPED.load(Ordering::SeqCst), 0);

    drop(execution);
    assert_eq!(DROPPED.load(Ordering::SeqCst), 1);
}

#[test]
fn sync_path_still_rejects_async_handlers_without_polling() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    async fn deferred() {
        CALLS.fetch_add(1, Ordering::SeqCst);
    }

    let commands = Commands::compose(|commands| {
        commands.register(deferred::COMMAND);
    })
    .unwrap();

    let err = execute_nested(
        "tool",
        &commands,
        &[],
        None,
        None,
        None,
        ["tool", "deferred"],
    )
    .unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
}

#[test]
#[should_panic(expected = "keep the original panic")]
fn natural_async_handler_panics_are_not_caught() {
    #[command]
    async fn fail() {
        panic!("keep the original panic");
    }

    let app = Application::new("tool").root(fail::COMMAND).unwrap();
    let _ = complete(execute_root_async(&app, None, ["tool"]));
}

#[test]
fn unsupported_async_return_type_is_rejected_before_the_handler_runs() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    async fn weird() -> u32 {
        CALLS.fetch_add(1, Ordering::SeqCst);
        42
    }

    let app = Application::new("tool").root(weird::COMMAND).unwrap();
    let err = complete(execute_root_async(&app, None, ["tool"])).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(
        err.message().contains("unsupported handler return"),
        "{err}"
    );
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
}

#[test]
fn async_handler_resolves_async_singleton_through_a_trait_binding() {
    mod declarations {
        use coconsole::singleton;

        pub trait Read {
            fn value(&self) -> u32;
        }

        pub struct Local;

        impl Read for Local {
            fn value(&self) -> u32 {
                3
            }
        }

        #[singleton(bind(reader = dyn Read + Send + Sync))]
        pub async fn local() -> Local {
            Local
        }
    }

    #[command]
    async fn show(reader: Arc<dyn declarations::Read + Send + Sync>) -> String {
        reader.value().to_string()
    }

    let mut services = Services::new();
    services.register(declarations::local::SERVICE).unwrap();

    let app = Application::new("tool")
        .services(services.freeze())
        .root(show::COMMAND)
        .unwrap();
    let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "3");
}

#[test]
fn async_handler_resolves_supertrait_thread_safe_trait_binding() {
    mod declarations {
        use coconsole::singleton;

        pub trait Read: Send + Sync {
            fn value(&self) -> u32;
        }

        pub struct Local;

        impl Read for Local {
            fn value(&self) -> u32 {
                5
            }
        }

        #[singleton(bind(reader = dyn Read))]
        pub async fn local() -> Local {
            Local
        }
    }

    #[command]
    async fn show(reader: Arc<dyn declarations::Read>) -> String {
        reader.value().to_string()
    }

    let mut services = Services::new();
    services.register(declarations::local::SERVICE).unwrap();

    let app = Application::new("tool")
        .services(services.freeze())
        .root(show::COMMAND)
        .unwrap();
    let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "5");
}

#[test]
fn async_services_resolve_async_dependencies_transitively() {
    mod declarations {
        use coconsole::service;

        pub struct Base(pub u32);
        pub struct Total(pub u32);

        #[service]
        pub async fn base() -> Base {
            Base(20)
        }

        #[service]
        pub async fn total(base: Base) -> Total {
            Total(base.0 + 22)
        }
    }

    #[command]
    async fn show(total: declarations::Total) -> String {
        total.0.to_string()
    }

    let mut services = Services::new();
    services.register(declarations::base::SERVICE).unwrap();
    services.register(declarations::total::SERVICE).unwrap();

    let app = Application::new("tool")
        .services(services.freeze())
        .root(show::COMMAND)
        .unwrap();
    let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "42");
}

#[test]
fn async_optional_dependency_is_none_only_when_absent() {
    mod declarations {
        use coconsole::service;

        pub struct Depot(pub u32);

        #[service]
        pub async fn depot() -> Depot {
            Depot(11)
        }
    }

    #[command]
    async fn show(depot: Option<declarations::Depot>) -> String {
        match depot {
            Some(depot) => depot.0.to_string(),
            None => "absent".to_owned(),
        }
    }

    let commands = Commands::compose(|commands| {
        commands.register(show::COMMAND);
    })
    .unwrap();
    let outcome = complete(execute_nested_async(
        "tool",
        &commands,
        &[],
        None,
        None,
        None,
        ["tool", "show"],
    ))
    .unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "absent");

    let mut services = Services::new();
    services.register(declarations::depot::SERVICE).unwrap();
    let registry = services.freeze();
    let outcome = complete(execute_nested_async(
        "tool",
        &commands,
        &[],
        Some(&registry),
        None,
        None,
        ["tool", "show"],
    ))
    .unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "11");
}

#[test]
fn async_handler_receives_opted_in_globals() {
    mod declarations {
        use coconsole::{Args, Commands, command, console};

        #[derive(Args)]
        pub struct Shared {
            #[flag]
            pub verbose: bool,
        }

        #[command]
        pub async fn show(#[globals] flags: Shared) -> String {
            flags.verbose.to_string()
        }

        #[console(globals = Shared)]
        pub fn register(commands: &mut Commands) {
            commands.register(show::COMMAND);
        }
    }

    // Compile-pass plus composition: the boxed globals downcast before the
    // `Send` future is built, so an async leaf can opt into them. (Executing
    // the binder end-to-end is covered by the sync globals fixtures; the
    // nested test path does not inject a globals binder.)
    let commands = Commands::compose(declarations::register).unwrap();
    assert_eq!(commands.names().collect::<Vec<_>>(), ["show"]);
    assert_eq!(
        commands.resolve_path(&["show"]).as_deref(),
        Some(&["show"][..])
    );
}

#[test]
#[should_panic(expected = "future did not complete within the block_on deadline")]
fn complete_times_out_after_the_deadline() {
    complete(std::future::pending::<()>());
}

#[test]
#[should_panic(expected = "probe future must complete immediately")]
fn complete_immediately_panics_on_a_pending_future() {
    complete_immediately(
        std::future::pending::<()>(),
        "probe future must complete immediately",
    );
}
