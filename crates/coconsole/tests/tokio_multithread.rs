//! Declarative multithread Tokio opt-in (#201): an application that opts in
//! on the composition draft runs on a `MultiThread` runtime, applications
//! that do not opt in stay on `current_thread`, and the nested-runtime
//! refusal and help fast path are unchanged.

#![cfg(feature = "tokio-multithread")]

use std::{
    process::ExitCode,
    sync::atomic::{AtomicUsize, Ordering},
};

use coconsole::{
    __internal::{SyncOutcome, TokioFlavor, execute_nested_tokio, execute_root_tokio},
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
fn root_opt_in_creates_a_multi_thread_runtime() {
    #[command]
    async fn greet(#[arg] name: String) -> String {
        format!("{name} on {}", flavor())
    }

    let app = Application::new("tool")
        .tokio_multithread()
        .root(greet::COMMAND)
        .unwrap();
    assert!(Handle::try_current().is_err());

    let outcome = execute_root_tokio(&app, None, ["tool", "World"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(
        *value.downcast::<String>().unwrap(),
        "World on multi_thread"
    );
    // The framework-owned runtime ended with the call; none leaks into the caller.
    assert!(Handle::try_current().is_err());
}

#[test]
fn root_without_opt_in_stays_on_current_thread() {
    #[command]
    async fn show() -> String {
        flavor().to_owned()
    }

    let app = Application::new("tool").root(show::COMMAND).unwrap();
    let outcome = execute_root_tokio(&app, None, ["tool"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "current_thread");
}

#[test]
fn nested_opt_in_creates_a_multi_thread_runtime() {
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
        TokioFlavor::MultiThread,
        ["tool", "show"],
    )
    .unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "multi_thread");
}

#[test]
fn nested_sync_leaf_keeps_the_synchronous_result_on_multi_thread() {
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
        TokioFlavor::MultiThread,
        ["tool", "plain"],
    )
    .unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "plain");
}

#[test]
fn multithread_entry_rejects_a_nested_runtime_without_polling() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    async fn greet() -> String {
        CALLS.fetch_add(1, Ordering::SeqCst);
        "polled".to_owned()
    }

    let app = Application::new("tool")
        .tokio_multithread()
        .root(greet::COMMAND)
        .unwrap();
    outer_runtime().block_on(async {
        let outcome = execute_root_tokio(&app, None, ["tool"]);
        let error = outcome.expect_err("nested runtime must be rejected, not silently created");
        assert!(
            error.message().contains("already inside a Tokio runtime"),
            "{error}"
        );
        assert_eq!(error.exit_code(), 1);
    });
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
}

#[test]
fn help_with_opt_in_inside_a_runtime_starts_no_runtime() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    async fn greet() -> String {
        CALLS.fetch_add(1, Ordering::SeqCst);
        "polled".to_owned()
    }

    let app = Application::new("tool")
        .tokio_multithread()
        .root(greet::COMMAND)
        .unwrap();
    outer_runtime().block_on(async {
        let outcome = execute_root_tokio(&app, None, ["tool", "--help"]).unwrap();
        assert!(matches!(outcome, SyncOutcome::Display(text) if text.contains("tool")));
    });
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
}

#[test]
fn owned_multi_thread_runtime_drives_timers() {
    #[command]
    async fn nap() -> String {
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        format!("slept on {}", flavor())
    }

    let app = Application::new("tool")
        .tokio_multithread()
        .root(nap::COMMAND)
        .unwrap();
    let SyncOutcome::Returned(value) = execute_root_tokio(&app, None, ["tool"]).unwrap() else {
        panic!("expected handler result")
    };
    assert_eq!(
        *value.downcast::<String>().unwrap(),
        "slept on multi_thread"
    );
}

#[test]
fn root_composed_setter_creates_a_multi_thread_runtime() {
    #[command]
    async fn show() -> String {
        flavor().to_owned()
    }

    let mut app = Application::new("tool").root(show::COMMAND).unwrap();
    app.tokio_multithread();

    let outcome = app.try_run_with_args(["tool"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "multi_thread\n");
    assert_eq!(outcome.stderr, "");
}

#[test]
fn command_composed_setter_creates_a_multi_thread_runtime() {
    #[command]
    async fn show() -> String {
        flavor().to_owned()
    }

    let commands = Commands::compose(|commands| {
        commands.register(show::COMMAND);
    })
    .unwrap();
    let mut app = Application::new("tool").commands(commands).unwrap();
    app.tokio_multithread();

    let outcome = app.try_run_with_args(["tool", "show"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "multi_thread\n");
    assert_eq!(outcome.stderr, "");
}

#[test]
fn setter_between_invocations_changes_later_calls_only() {
    #[command]
    async fn show() -> String {
        flavor().to_owned()
    }

    let mut app = Application::new("tool").root(show::COMMAND).unwrap();
    let SyncOutcome::Returned(value) = execute_root_tokio(&app, None, ["tool"]).unwrap() else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "current_thread");

    app.tokio_multithread();
    assert_eq!(app.try_run_with_args(["tool"]).stdout, "multi_thread\n");
    assert_eq!(app.try_run_with_args(["tool"]).stdout, "multi_thread\n");
}

#[test]
fn draft_setter_before_commands_composition_still_selects_multi_thread() {
    #[command]
    async fn show() -> String {
        flavor().to_owned()
    }

    let commands = Commands::compose(|commands| {
        commands.register(show::COMMAND);
    })
    .unwrap();
    let app = Application::new("tool")
        .tokio_multithread()
        .commands(commands)
        .unwrap();
    assert_eq!(
        app.try_run_with_args(["tool", "show"]).stdout,
        "multi_thread\n"
    );
}
