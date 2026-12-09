//! Regression probes adopted from independent verification of #200: each
//! `run_tokio` call owns a fresh `current_thread` runtime (time enabled),
//! help/version stay display-only, handler errors survive the runtime, and
//! nested refusal never poisons the caller's runtime.

#![cfg(feature = "tokio")]

use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole::{
    __internal::{CommandError, CommandResult, SyncOutcome, execute_root_tokio},
    Application, command,
};
use tokio::runtime::{Handle, RuntimeFlavor};

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
}

// S3/S4: each call owns a fresh current_thread runtime and leaks none.
#[test]
fn sequential_calls_get_fresh_current_thread_runtimes() {
    #[command]
    async fn flavor_now() -> String {
        format!("{:?}", Handle::current().runtime_flavor())
    }
    let app = Application::new("tool").root(flavor_now::COMMAND).unwrap();
    for _ in 0..2 {
        assert!(Handle::try_current().is_err());
        let SyncOutcome::Returned(value) = execute_root_tokio(&app, None, ["tool"]).unwrap() else {
            panic!("expected handler result")
        };
        assert_eq!(*value.downcast::<String>().unwrap(), "CurrentThread");
        assert!(
            Handle::try_current().is_err(),
            "runtime leaked into the caller"
        );
    }
}

// S3: the owned runtime enables time, matching the declared rt+time feature.
#[test]
fn owned_runtime_drives_timers() {
    #[command]
    async fn nap() -> String {
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        "slept".to_owned()
    }
    let app = Application::new("tool").root(nap::COMMAND).unwrap();
    let SyncOutcome::Returned(value) = execute_root_tokio(&app, None, ["tool"]).unwrap() else {
        panic!("expected handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "slept");
}

// S2/S4: version stays display-only inside an existing runtime.
#[test]
fn version_inside_runtime_is_display_only() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    #[command]
    async fn greet() -> String {
        CALLS.fetch_add(1, Ordering::SeqCst);
        "x".to_owned()
    }
    let app = Application::new("tool")
        .version("1.2.3")
        .root(greet::COMMAND)
        .unwrap();
    runtime().block_on(async {
        let outcome = execute_root_tokio(&app, Some("1.2.3"), ["tool", "--version"]).unwrap();
        assert!(matches!(outcome, SyncOutcome::Display(text) if text.contains("1.2.3")));
    });
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
}

// S2: a handler's own error result survives the owned runtime unchanged.
#[test]
fn handler_error_propagates_through_owned_runtime() {
    #[command]
    async fn failing() -> CommandResult<String> {
        Err(CommandError::invalid_usage("nope"))
    }
    let app = Application::new("tool").root(failing::COMMAND).unwrap();
    let SyncOutcome::Returned(value) = execute_root_tokio(&app, None, ["tool"]).unwrap() else {
        panic!("expected handler result")
    };
    let result = *value.downcast::<CommandResult<String>>().unwrap();
    assert_eq!(result.unwrap_err().exit_code(), 2);
}

// S6: an entered handle is an existing runtime; refusal does not poison it.
#[test]
fn nested_refusal_with_entered_handle_keeps_outer_runtime_usable() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    #[command]
    async fn count() -> String {
        CALLS.fetch_add(1, Ordering::SeqCst);
        "polled".to_owned()
    }
    let app = Application::new("tool").root(count::COMMAND).unwrap();
    let outer = runtime();
    {
        let _guard = outer.handle().enter();
        let error = execute_root_tokio(&app, None, ["tool"]).unwrap_err();
        assert_eq!(error.exit_code(), 1);
    }
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
    outer.block_on(async {
        assert_eq!(
            Handle::current().runtime_flavor(),
            RuntimeFlavor::CurrentThread
        );
    });
}

// S7: both public application types expose run_tokio.
#[test]
fn both_application_types_expose_run_tokio() {
    let _root: fn(coconsole::RootApplication<()>) -> std::process::ExitCode =
        coconsole::RootApplication::<()>::run_tokio;
    let _nested: fn(coconsole::CommandApplication) -> std::process::ExitCode =
        coconsole::CommandApplication::run_tokio;
}
