//! After-hook dispatch on the framework-owned Tokio path: after
//! hooks run in reverse registration order after the handler, exactly like
//! the caller-polled async path, and a failing after hook does not replace
//! the primary result.

#![cfg(feature = "tokio")]

mod common;
use common::{exec_root_tokio, record, returned, take_calls};

use coconsole::{Hooks, command};

mod hooks {
    use coconsole::{CommandError, after};

    use super::record;

    #[after]
    pub async fn async_first() -> Result<(), CommandError> {
        record("async_first");
        Ok(())
    }

    #[after]
    pub fn sync_second() -> Result<(), CommandError> {
        record("sync_second");
        Ok(())
    }

    #[after]
    pub async fn failing() -> Result<(), CommandError> {
        record("failing");
        Err(CommandError::general("tokio after hook failed"))
    }
}

#[command]
async fn leaf() -> String {
    record("handler");
    "tokio-result".to_string()
}

#[test]
fn tokio_path_runs_after_hooks_in_reverse_order_and_preserves_primary() {
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_first::HOOK);
        hooks.register(hooks::sync_second::HOOK);
    })
    .unwrap();
    assert_eq!(
        returned(exec_root_tokio(None, set, leaf::COMMAND).unwrap()),
        "tokio-result"
    );
    assert_eq!(take_calls(), ["handler", "sync_second", "async_first"]);

    // A failing after hook (executed first in reverse order) neither
    // replaces the primary result nor skips the remaining hook.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_second::HOOK);
        hooks.register(hooks::failing::HOOK);
    })
    .unwrap();
    assert_eq!(
        returned(exec_root_tokio(None, set, leaf::COMMAND).unwrap()),
        "tokio-result"
    );
    assert_eq!(take_calls(), ["handler", "failing", "sync_second"]);
}
