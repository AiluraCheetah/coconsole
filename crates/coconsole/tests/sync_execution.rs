//! The same declarative companions carry parsing, binding, and execution.

mod common;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::common::{SyncOutcome, execute_nested, execute_root};
use coconsole::{Application, Args, CommandError, Commands, command};

#[test]
fn root_displays_or_binds_before_invoking() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    type CountResult = Result<String, CommandError>;

    #[command]
    fn count(#[flag(short = 'v')] verbose: bool, #[arg] number: u32) -> CountResult {
        CALLS.fetch_add(1, Ordering::Relaxed);
        Ok((number + u32::from(verbose)).to_string())
    }

    let app = Application::new("tool").root(count::COMMAND).unwrap();
    assert_eq!(CALLS.load(Ordering::Relaxed), 0);
    for flag in ["--help", "--version"] {
        let outcome = execute_root(&app, Some("0.1.0"), ["tool", flag]).unwrap();
        assert!(matches!(outcome, SyncOutcome::Display(text) if text.contains("tool")));
    }
    let err = execute_root(&app, None, ["tool", "bad"]).unwrap_err();
    assert_eq!(err.exit_code(), 2);
    assert_eq!(CALLS.load(Ordering::Relaxed), 0);

    let outcome = execute_root(&app, None, ["tool", "-v", "41"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(value.downcast::<CountResult>().unwrap().unwrap(), "42");
    assert_eq!(CALLS.load(Ordering::Relaxed), 1);
}

#[test]
fn nested_route_executes_only_the_selected_leaf_with_its_own_binder() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[derive(Args)]
    struct Input {
        #[arg]
        count: u32,
        #[flag]
        reverse: bool,
    }

    #[command]
    fn test(#[args] input: Input, #[arg] label: String) -> String {
        CALLS.fetch_add(1, Ordering::Relaxed);
        format!("{}:{label}:{}", input.count, input.reverse)
    }

    #[command]
    fn skip() {
        panic!("unselected command")
    }

    let commands = Commands::compose(|commands| {
        commands.register(skip::COMMAND);
        commands.group("project", |commands| {
            commands.group("ci", |commands| commands.register(test::COMMAND));
        });
    })
    .unwrap();

    for args in [
        ["tool", "project", "ci", "test", "bad", "value"],
        ["tool", "project", "ci", "missing", "42", "value"],
    ] {
        assert_eq!(
            execute_nested("tool", &commands, &[], None, None, None, args)
                .unwrap_err()
                .exit_code(),
            2,
        );
    }
    assert_eq!(CALLS.load(Ordering::Relaxed), 0);

    let outcome = execute_nested(
        "tool",
        &commands,
        &[],
        None,
        None,
        None,
        ["tool", "project", "ci", "test", "42", "value", "--reverse"],
    )
    .unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "42:value:true");
    assert_eq!(CALLS.load(Ordering::Relaxed), 1);
}

#[test]
fn unsupported_modes_do_not_construct_futures_or_services() {
    struct Service;

    // A sync injected handler without a supplied registry fails before the
    // handler; an async handler keeps no sync adapter at all.
    #[command]
    fn injected(service: Service) {
        let _ = service;
        panic!("must not invoke");
    }

    #[command]
    async fn deferred() {
        panic!("must not poll");
    }

    let commands = Commands::compose(|commands| {
        commands.register(injected::COMMAND);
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
        ["tool", "injected"],
    )
    .unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(
        err.message().contains("no frozen service registry"),
        "{err}"
    );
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
}

#[test]
#[should_panic(expected = "keep the original panic")]
fn natural_handler_panics_are_not_caught() {
    #[command]
    fn fail() {
        panic!("keep the original panic");
    }

    let app = Application::new("tool").root(fail::COMMAND).unwrap();
    let _ = execute_root(&app, None, ["tool"]);
}
