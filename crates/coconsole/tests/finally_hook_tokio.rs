//! Finally-hook dispatch on the framework-owned Tokio path (#208):
//! finally hooks run in reverse registration order after the handler,
//! exactly like the caller-polled async path; a failing finalizer does
//! not replace the primary result, and a before-hook failure still
//! finalizes.

#![cfg(feature = "tokio")]

use std::sync::Mutex;

use coconsole::__internal::{SyncOutcome, execute_root_tokio};
use coconsole::{Application, Hooks, command};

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
    pub fn failing_before() -> Result<(), CommandError> {
        record("failing_before");
        Err(CommandError::general("tokio before hook failed"))
    }

    #[finally]
    pub async fn async_first() -> Result<(), CommandError> {
        record("async_first");
        Ok(())
    }

    #[finally]
    pub fn sync_second() -> Result<(), CommandError> {
        record("sync_second");
        Ok(())
    }

    #[finally]
    pub async fn failing() -> Result<(), CommandError> {
        record("failing");
        Err(CommandError::general("tokio finally hook failed"))
    }
}

#[command]
async fn leaf() -> String {
    record("handler");
    "tokio-result".to_string()
}

#[test]
fn tokio_path_runs_finally_hooks_in_reverse_order_and_preserves_primary() {
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_first::HOOK);
        hooks.register(hooks::sync_second::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(leaf::COMMAND)
        .unwrap();
    let SyncOutcome::Returned(value) = execute_root_tokio(&app, None, ["tool"]).unwrap() else {
        panic!("expected handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "tokio-result");
    assert_eq!(take_calls(), ["handler", "sync_second", "async_first"]);

    // A failing finalizer (executed first in reverse order) neither
    // replaces the primary result nor skips the remaining hook.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_second::HOOK);
        hooks.register(hooks::failing::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(leaf::COMMAND)
        .unwrap();
    let SyncOutcome::Returned(value) = execute_root_tokio(&app, None, ["tool"]).unwrap() else {
        panic!("expected handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "tokio-result");
    assert_eq!(take_calls(), ["handler", "failing", "sync_second"]);

    // A before-hook failure prevents the handler but still finalizes.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_before::HOOK);
        hooks.register(hooks::async_first::HOOK);
        hooks.register(hooks::sync_second::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(leaf::COMMAND)
        .unwrap();
    let error = execute_root_tokio(&app, None, ["tool"]).unwrap_err();
    assert_eq!(error.message(), "tokio before hook failed");
    assert_eq!(
        take_calls(),
        ["failing_before", "sync_second", "async_first"]
    );
}
