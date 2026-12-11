//! After-hook dispatch: reverse registration order after the
//! handler outcome exists, for successful and failed handlers alike, on the
//! sync and async paths, without replacing the primary outcome. Exercised
//! end-to-end through composed applications and the nested executors.
//!
//! One sequential test owns the recording static so scenarios cannot race.

use coconsole::__internal::{SyncOutcome, execute_root};
use coconsole::{Application, Hooks};
use coconsole_test_support::complete;

mod common;
use common::{
    async_failing_leaf, async_leaf, exec_nested_async, exec_nested_sync, exec_root_async,
    exec_root_sync, record, registry, returned, returned_result, sync_failing_leaf,
    sync_injected_leaf, sync_leaf, take_calls,
};

mod hooks {
    use coconsole::{CommandError, after, before};

    use super::record;

    #[before]
    pub fn failing_before() -> Result<(), CommandError> {
        record("failing_before");
        Err(CommandError::general("before hook failed"))
    }

    #[after]
    pub fn after_a() -> Result<(), CommandError> {
        record("after_a");
        Ok(())
    }

    #[after]
    pub fn after_b(config: String) -> Result<(), CommandError> {
        record(format!("after_b:{config}"));
        Ok(())
    }

    #[after]
    pub fn after_c() -> Result<(), CommandError> {
        record("after_c");
        Ok(())
    }

    #[after]
    pub async fn async_after_a() -> Result<(), CommandError> {
        record("async_after_a");
        Ok(())
    }

    #[after]
    pub async fn async_after_b() -> Result<(), CommandError> {
        record("async_after_b");
        Ok(())
    }

    #[after]
    pub fn failing_after() -> Result<(), CommandError> {
        record("failing_after");
        Err(CommandError::general("after hook failed"))
    }

    #[after]
    pub async fn failing_async_after() -> Result<(), CommandError> {
        record("failing_async_after");
        Err(CommandError::invalid_usage("async after hook failed"))
    }
}

#[test]
fn after_hook_dispatch_contract() {
    // A. Sync success: handler first, then after hooks in reverse
    // registration order, with service injection into the sync after hook.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::after_b::HOOK);
        hooks.register(hooks::after_c::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(Some(registry()), set, sync_leaf::COMMAND).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(
        take_calls(),
        ["handler", "after_c", "after_b:ready", "after_a"]
    );

    // B. Failed handler (boxed command-result failure): after hooks still
    // run in reverse order and the primary failure is preserved verbatim.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::after_c::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(None, set, sync_failing_leaf::COMMAND).unwrap();
    let error = returned_result(outcome).unwrap_err();
    assert_eq!(error.message(), "handler failed");
    assert_eq!(error.exit_code(), 2);
    assert_eq!(take_calls(), ["handler", "after_c", "after_a"]);

    // C. Adapter failure before the handler body (missing registry): the
    // outcome exists as the primary failure, after hooks still observe it
    // in reverse order, and the handler body never ran.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::after_c::HOOK);
    })
    .unwrap();
    let error = exec_root_sync(None, set, sync_injected_leaf::COMMAND).unwrap_err();
    assert!(
        error.message().contains("no frozen service registry"),
        "unexpected error: {}",
        error.message()
    );
    assert_eq!(error.exit_code(), 1);
    assert_eq!(take_calls(), ["after_c", "after_a"]);

    // D. A failing after hook neither replaces a successful primary result
    // nor skips the remaining after hooks (registration order a, failing,
    // c runs c, failing, a).
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::failing_after::HOOK);
        hooks.register(hooks::after_c::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(
        take_calls(),
        ["handler", "after_c", "failing_after", "after_a"]
    );

    // E. Failed handler plus failing after hook: the handler failure stays
    // primary (kind/message/exit code verbatim).
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_after::HOOK);
        hooks.register(hooks::after_a::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(None, set, sync_failing_leaf::COMMAND).unwrap();
    let error = returned_result(outcome).unwrap_err();
    assert_eq!(error.message(), "handler failed");
    assert_eq!(error.exit_code(), 2);
    assert_eq!(take_calls(), ["handler", "after_a", "failing_after"]);

    // F. Async success with mixed hook modes in reverse order, handler
    // async: registration async_a, sync_a, async_b runs async_b, sync_a,
    // async_a after the handler.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_after_a::HOOK);
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::async_after_b::HOOK);
    })
    .unwrap();
    let outcome = complete(exec_root_async(None, set, async_leaf::COMMAND)).unwrap();
    assert_eq!(returned(outcome), "async-result");
    assert_eq!(
        take_calls(),
        ["handler", "async_after_b", "after_a", "async_after_a"]
    );

    // G. Async failed handler: after hooks run in reverse order and the
    // primary failure is preserved.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_after_a::HOOK);
        hooks.register(hooks::after_a::HOOK);
    })
    .unwrap();
    let outcome = complete(exec_root_async(None, set, async_failing_leaf::COMMAND)).unwrap();
    let error = returned_result(outcome).unwrap_err();
    assert_eq!(error.message(), "async handler failed");
    assert_eq!(error.exit_code(), 1);
    assert_eq!(take_calls(), ["handler", "after_a", "async_after_a"]);

    // H. Async path with a failing async after hook: remaining hooks still
    // run in reverse order and the successful primary result is preserved.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::failing_async_after::HOOK);
    })
    .unwrap();
    let outcome = complete(exec_root_async(None, set, async_leaf::COMMAND)).unwrap();
    assert_eq!(returned(outcome), "async-result");
    assert_eq!(take_calls(), ["handler", "failing_async_after", "after_a"]);

    // I. The sync path never polls an async after hook: sync hooks still
    // run in reverse order around the skipped entry and the primary
    // result is preserved.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::async_after_a::HOOK);
        hooks.register(hooks::after_c::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler", "after_c", "after_a"]);

    // J. A failed before hook prevents the handler, so no handler outcome
    // exists and no after hooks run; the before failure stays primary.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_before::HOOK);
        hooks.register(hooks::after_a::HOOK);
    })
    .unwrap();
    let error = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap_err();
    assert_eq!(error.message(), "before hook failed");
    assert_eq!(take_calls(), ["failing_before"]);

    // K. Help and version stay display-only: no after hooks run.
    let set = Hooks::compose(|hooks| hooks.register(hooks::after_a::HOOK)).unwrap();
    let app = Application::new("tool")
        .version("1.0")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let help = execute_root(&app, Some("1.0"), ["tool", "--help"]).unwrap();
    assert!(matches!(help, SyncOutcome::Display(_)));
    let version = execute_root(&app, Some("1.0"), ["tool", "--version"]).unwrap();
    assert!(matches!(version, SyncOutcome::Display(text) if text.contains("1.0")));
    assert_eq!(take_calls(), Vec::<String>::new());

    // L. Nested executors receive the same set and reverse-order contract.

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::after_c::HOOK);
    })
    .unwrap();
    let outcome = exec_nested_sync(None, set, sync_leaf::COMMAND, &["tool", "sync-leaf"]).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler", "after_c", "after_a"]);

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_after_a::HOOK);
        hooks.register(hooks::after_a::HOOK);
    })
    .unwrap();
    let outcome = complete(exec_nested_async(
        None,
        set,
        async_leaf::COMMAND,
        &["tool", "async-leaf"],
    ))
    .unwrap();
    assert_eq!(returned(outcome), "async-result");
    assert_eq!(take_calls(), ["handler", "after_a", "async_after_a"]);

    // M. No hooks supplied: the handler runs exactly as before.
    let app = Application::new("tool").root(sync_leaf::COMMAND).unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler"]);
}
