//! Independent verifier probes for #208 on the framework-owned Tokio path:
//! root and nested executors finalize in reverse registration order, the
//! synchronous fallback inside the async invoke still runs async
//! finalizers, a before-hook failure still finalizes, and display paths
//! start no hooks. One sequential test owns the recording static so the
//! scenarios cannot race.

#![cfg(feature = "tokio")]

use std::sync::Mutex;

use coconsole::__internal::{SyncOutcome, TokioFlavor, execute_nested_tokio, execute_root_tokio};
use coconsole::{Application, CommandError, Commands, Hooks, command};

static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn record(value: impl Into<String>) {
    CALLS.lock().unwrap().push(value.into());
}

fn take_calls() -> Vec<String> {
    core::mem::take(&mut *CALLS.lock().unwrap())
}

mod hooks {
    use coconsole::{CommandError, before, finally};

    use super::record;

    #[before]
    pub fn before_fail() -> Result<(), CommandError> {
        record("before_fail");
        Err(CommandError::general("tokio before boom"))
    }

    #[finally]
    pub fn fin_a() -> Result<(), CommandError> {
        record("fin_a");
        Ok(())
    }

    #[finally]
    pub fn fin_fail() -> Result<(), CommandError> {
        record("fin_fail");
        Err(CommandError::general("tokio finalizer boom"))
    }

    #[finally]
    pub async fn async_fin() -> Result<(), CommandError> {
        record("async_fin");
        Ok(())
    }
}

#[command]
async fn async_leaf() -> String {
    record("handler");
    "async-result".to_string()
}

#[command]
fn sync_leaf() -> String {
    record("handler");
    "sync-result".to_string()
}

fn returned(outcome: SyncOutcome) -> String {
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected handler result")
    };
    *value.downcast::<String>().unwrap()
}

#[test]
fn tokio_paths_finalize_root_and_nested_in_reverse_order() {
    // Root, async handler, mixed finalizers: reverse registration order.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::fin_a::HOOK);
        hooks.register(hooks::async_fin::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    assert_eq!(
        returned(execute_root_tokio(&app, None, ["tool"]).unwrap()),
        "async-result"
    );
    assert_eq!(take_calls(), ["handler", "async_fin", "fin_a"]);

    // Root, before-hook failure: still finalizes.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::before_fail::HOOK);
        hooks.register(hooks::fin_a::HOOK);
        hooks.register(hooks::async_fin::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    let error = execute_root_tokio(&app, None, ["tool"]).unwrap_err();
    assert_eq!(error.message(), "tokio before boom");
    assert_eq!(take_calls(), ["before_fail", "async_fin", "fin_a"]);

    let commands = Commands::compose(|commands| {
        commands.register(sync_leaf::COMMAND);
    })
    .unwrap();
    // Nested, sync-only leaf through the sync fallback in `invoke_async`;
    // the async finalizer is still awaited afterwards.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::fin_a::HOOK);
        hooks.register(hooks::async_fin::HOOK);
    })
    .unwrap();
    let outcome = execute_nested_tokio(
        "tool",
        &commands,
        &[],
        None,
        Some(&set),
        None,
        TokioFlavor::CurrentThread,
        ["tool", "sync-leaf"],
    )
    .unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler", "async_fin", "fin_a"]);

    // Nested, failing finalizer first in reverse order: the primary result
    // is preserved and the remaining finalizer still runs.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::fin_a::HOOK);
        hooks.register(hooks::fin_fail::HOOK);
    })
    .unwrap();
    let outcome = execute_nested_tokio(
        "tool",
        &commands,
        &[],
        None,
        Some(&set),
        None,
        TokioFlavor::CurrentThread,
        ["tool", "sync-leaf"],
    )
    .unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler", "fin_fail", "fin_a"]);
    // Help stays display-only on the Tokio path: no runtime starts and no
    // finally hook runs.
    let set = Hooks::compose(|hooks| hooks.register(hooks::fin_a::HOOK)).unwrap();
    let app = Application::new("tool")
        .version("1.0")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    assert!(matches!(
        execute_root_tokio(&app, Some("1.0"), ["tool", "--help"]).unwrap(),
        SyncOutcome::Display(_)
    ));
    assert_eq!(take_calls(), Vec::<String>::new());
}
