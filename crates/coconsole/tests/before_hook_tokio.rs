//! Before-hook dispatch on the framework-owned Tokio path (#206): the async
//! entry point polls async before hooks in registration order before the
//! handler, exactly like the caller-polled async path.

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
    use coconsole::{CommandError, before};

    use super::record;

    #[before]
    pub async fn async_first() -> Result<(), CommandError> {
        record("async_first");
        Ok(())
    }

    #[before]
    pub fn sync_second() -> Result<(), CommandError> {
        record("sync_second");
        Ok(())
    }

    #[before]
    pub async fn failing() -> Result<(), CommandError> {
        record("failing");
        Err(CommandError::general("tokio before hook failed"))
    }
}

#[command]
async fn leaf() -> String {
    record("handler");
    "tokio-result".to_string()
}

#[test]
fn tokio_path_runs_before_hooks_in_order_and_honours_failure() {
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
    assert_eq!(take_calls(), ["async_first", "sync_second", "handler"]);

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_second::HOOK);
        hooks.register(hooks::failing::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(leaf::COMMAND)
        .unwrap();
    let error = execute_root_tokio(&app, None, ["tool"]).unwrap_err();
    assert_eq!(error.message(), "tokio before hook failed");
    assert_eq!(take_calls(), ["sync_second", "failing"]);
}
