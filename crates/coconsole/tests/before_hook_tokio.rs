//! Before-hook dispatch on the framework-owned Tokio path: the async
//! entry point polls async before hooks in registration order before the
//! handler, exactly like the caller-polled async path.

#![cfg(feature = "tokio")]

mod common;
use common::{exec_root_tokio, record, returned, take_calls};

use coconsole::{Hooks, command};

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
    assert_eq!(
        returned(exec_root_tokio(None, set, leaf::COMMAND).unwrap()),
        "tokio-result"
    );
    assert_eq!(take_calls(), ["async_first", "sync_second", "handler"]);

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_second::HOOK);
        hooks.register(hooks::failing::HOOK);
    })
    .unwrap();
    let error = exec_root_tokio(None, set, leaf::COMMAND).unwrap_err();
    assert_eq!(error.message(), "tokio before hook failed");
    assert_eq!(take_calls(), ["sync_second", "failing"]);
}
