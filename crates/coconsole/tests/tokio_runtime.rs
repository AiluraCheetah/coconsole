//! Optional Tokio integration (#200): the framework-owned entry creates a
//! `current_thread` runtime outside any existing runtime, refuses nested
//! use instead of silently creating a second runtime, and leaves help and
//! the synchronous contract runtime-free. Reuse of a caller-owned runtime
//! stays on the caller-polled `run_async` path.

#![cfg(feature = "tokio")]

use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole::{
    __internal::{
        SyncOutcome, TokioFlavor, execute_nested_tokio, execute_root_async, execute_root_tokio,
    },
    Application, Commands, command,
};
use tokio::runtime::{Handle, RuntimeFlavor};

fn flavor() -> &'static str {
    match Handle::current().runtime_flavor() {
        RuntimeFlavor::CurrentThread => "current_thread",
        RuntimeFlavor::MultiThread => "multi_thread",
        _ => "other",
    }
}

fn outer_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
}

#[test]
fn tokio_root_creates_a_current_thread_runtime() {
    #[command]
    async fn greet(#[arg] name: String) -> String {
        format!("{name} on {}", flavor())
    }

    let app = Application::new("tool").root(greet::COMMAND).unwrap();
    assert!(Handle::try_current().is_err());

    let outcome = execute_root_tokio(&app, None, ["tool", "World"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(
        *value.downcast::<String>().unwrap(),
        "World on current_thread"
    );
    // The framework-owned runtime ended with the call; none leaks into the caller.
    assert!(Handle::try_current().is_err());
}

#[test]
fn tokio_nested_creates_a_current_thread_runtime() {
    #[command]
    async fn show() -> String {
        flavor().to_owned()
    }

    let commands = Commands::compose(|commands| {
        commands.register(show::COMMAND);
    })
    .unwrap();

    let outcome = execute_nested_tokio(
        "tool",
        &commands,
        &[],
        None,
        None,
        None,
        TokioFlavor::CurrentThread,
        ["tool", "show"],
    )
    .unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "current_thread");
}

#[test]
fn tokio_nested_sync_leaf_keeps_the_synchronous_result() {
    #[command]
    fn plain() -> String {
        "plain".to_owned()
    }

    let commands = Commands::compose(|commands| {
        commands.register(plain::COMMAND);
    })
    .unwrap();

    let outcome = execute_nested_tokio(
        "tool",
        &commands,
        &[],
        None,
        None,
        None,
        TokioFlavor::CurrentThread,
        ["tool", "plain"],
    )
    .unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "plain");
}

#[test]
fn tokio_entry_rejects_a_nested_runtime_without_polling() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    async fn greet() -> String {
        CALLS.fetch_add(1, Ordering::SeqCst);
        "polled".to_owned()
    }

    let app = Application::new("tool").root(greet::COMMAND).unwrap();
    outer_runtime().block_on(async {
        let outcome = execute_root_tokio(&app, None, ["tool"]);
        let error = outcome.expect_err("nested runtime must be rejected, not silently created");
        assert!(
            error.message().contains("already inside a Tokio runtime"),
            "{error}"
        );
        assert!(error.message().contains("run_async"), "{error}");
        assert_eq!(error.exit_code(), 1);
    });
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
}

#[test]
fn help_inside_an_existing_runtime_starts_no_runtime() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    async fn greet() -> String {
        CALLS.fetch_add(1, Ordering::SeqCst);
        "polled".to_owned()
    }

    let app = Application::new("tool").root(greet::COMMAND).unwrap();
    outer_runtime().block_on(async {
        let outcome = execute_root_tokio(&app, None, ["tool", "--help"]).unwrap();
        assert!(matches!(outcome, SyncOutcome::Display(text) if text.contains("tool")));
    });
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
}

#[test]
fn caller_runtime_reuse_polls_the_async_path_on_its_own_runtime() {
    #[command]
    async fn greet() -> String {
        flavor().to_owned()
    }

    let app = Application::new("tool").root(greet::COMMAND).unwrap();
    outer_runtime().block_on(async {
        let outcome = execute_root_async(&app, None, ["tool"]).await.unwrap();
        let SyncOutcome::Returned(value) = outcome else {
            panic!("expected native handler result")
        };
        assert_eq!(*value.downcast::<String>().unwrap(), "current_thread");
    });
}

// The declared multithread choice is never silently downgraded: without
// the tokio-multithread feature the call fails before polling.
#[cfg(not(feature = "tokio-multithread"))]
#[test]
fn multithread_flavor_without_the_feature_fails_without_polling() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    async fn greet() -> String {
        CALLS.fetch_add(1, Ordering::SeqCst);
        "polled".to_owned()
    }

    let commands = Commands::compose(|commands| {
        commands.register(greet::COMMAND);
    })
    .unwrap();

    let error = execute_nested_tokio(
        "tool",
        &commands,
        &[],
        None,
        None,
        None,
        TokioFlavor::MultiThread,
        ["tool", "greet"],
    )
    .unwrap_err();
    assert!(error.message().contains("tokio-multithread"), "{error}");
    assert_eq!(error.exit_code(), 1);
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
}
