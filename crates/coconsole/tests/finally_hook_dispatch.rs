//! Finally-hook dispatch for #208: registered `#[finally]` hooks run in
//! reverse registration order on every initiated lifecycle path — success,
//! handler failure, before-hook failure, and adapter failure — on the sync
//! and async paths, without replacing the primary outcome. Exercised
//! end-to-end through composed applications and the nested executors.
//!
//! One sequential test owns the recording static so scenarios cannot race.

use std::{
    sync::Mutex,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

use coconsole::__internal::{
    CommandResult, SyncOutcome, execute_nested, execute_nested_async, execute_root,
    execute_root_async,
};
use coconsole::{Application, CommandError, Commands, FrozenServices, Hooks, Services, command};

static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn record(value: impl Into<String>) {
    CALLS.lock().unwrap().push(value.into());
}

fn take_calls() -> Vec<String> {
    core::mem::take(&mut *CALLS.lock().unwrap())
}

fn complete<T>(future: impl std::future::Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(value) => return value,
            Poll::Pending => {
                assert!(
                    Instant::now() < deadline,
                    "future did not complete within the block_on deadline"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

mod hooks {
    use coconsole::{CommandError, after, before, finally, service};

    use super::record;

    #[service]
    pub fn config() -> String {
        "ready".to_string()
    }

    #[before]
    pub fn failing_before() -> Result<(), CommandError> {
        record("failing_before");
        Err(CommandError::general("before hook failed"))
    }

    #[before]
    pub async fn async_failing_before() -> Result<(), CommandError> {
        record("async_failing_before");
        Err(CommandError::general("async before hook failed"))
    }

    #[before]
    pub async fn async_before_ok() -> Result<(), CommandError> {
        record("async_before_ok");
        Ok(())
    }

    #[after]
    pub fn after_a() -> Result<(), CommandError> {
        record("after_a");
        Ok(())
    }

    #[finally]
    pub fn finally_a() -> Result<(), CommandError> {
        record("finally_a");
        Ok(())
    }

    #[finally]
    pub fn finally_b(config: String) -> Result<(), CommandError> {
        record(format!("finally_b:{config}"));
        Ok(())
    }

    #[finally]
    pub fn finally_c() -> Result<(), CommandError> {
        record("finally_c");
        Ok(())
    }

    #[finally]
    pub async fn async_finally_a() -> Result<(), CommandError> {
        record("async_finally_a");
        Ok(())
    }

    #[finally]
    pub async fn async_finally_b() -> Result<(), CommandError> {
        record("async_finally_b");
        Ok(())
    }

    #[finally]
    pub fn failing_finally() -> Result<(), CommandError> {
        record("failing_finally");
        Err(CommandError::general("finally hook failed"))
    }

    #[finally]
    pub fn failing_finally_2() -> Result<(), CommandError> {
        record("failing_finally_2");
        Err(CommandError::invalid_usage("second finally hook failed"))
    }

    #[finally]
    pub async fn failing_async_finally() -> Result<(), CommandError> {
        record("failing_async_finally");
        Err(CommandError::general("async finally hook failed"))
    }
}

#[command]
fn sync_leaf() -> String {
    record("handler");
    "sync-result".to_string()
}

#[command]
async fn async_leaf() -> String {
    record("handler");
    "async-result".to_string()
}

#[command]
fn sync_failing_leaf() -> CommandResult<String> {
    record("handler");
    Err(CommandError::invalid_usage("handler failed"))
}

#[command]
async fn async_failing_leaf() -> CommandResult<String> {
    record("handler");
    Err(CommandError::general("async handler failed"))
}

#[command]
fn sync_injected_leaf(config: String) -> String {
    record("handler");
    config
}

fn registry() -> FrozenServices {
    let mut services = Services::new();
    services.register(hooks::config::SERVICE).unwrap();
    services.freeze()
}

fn returned(outcome: SyncOutcome) -> String {
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    *value.downcast::<String>().unwrap()
}

fn returned_result(outcome: SyncOutcome) -> Result<String, CommandError> {
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    *value.downcast::<CommandResult<String>>().unwrap()
}

#[test]
fn finally_hook_dispatch_contract() {
    // A. Sync success: handler first, then finally hooks in reverse
    // registration order, with service injection into the sync finalizer.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::finally_b::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .services(registry())
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(
        take_calls(),
        ["handler", "finally_c", "finally_b:ready", "finally_a"]
    );

    // B. Failed handler (boxed command-result failure): finally hooks still
    // run in reverse order and the primary failure is preserved verbatim.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_failing_leaf::COMMAND)
        .unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    let error = returned_result(outcome).unwrap_err();
    assert_eq!(error.message(), "handler failed");
    assert_eq!(error.exit_code(), 2);
    assert_eq!(take_calls(), ["handler", "finally_c", "finally_a"]);

    // C. Adapter failure before the handler body (missing registry): the
    // handler body never ran, but the initiated lifecycle still finalizes —
    // after hooks observe the outcome, then finally hooks run in reverse.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_injected_leaf::COMMAND)
        .unwrap();
    let error = execute_root(&app, None, ["tool"]).unwrap_err();
    assert!(
        error.message().contains("no frozen service registry"),
        "unexpected error: {}",
        error.message()
    );
    assert_eq!(error.exit_code(), 1);
    assert_eq!(take_calls(), ["after_a", "finally_c", "finally_a"]);

    // D. Multiple failing finalizers: every finalizer still runs in reverse
    // order and the successful primary result is preserved (retention for
    // the reporting contract is #209).
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::failing_finally::HOOK);
        hooks.register(hooks::failing_finally_2::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(
        take_calls(),
        [
            "handler",
            "finally_c",
            "failing_finally_2",
            "failing_finally",
            "finally_a"
        ]
    );

    // E. Failed handler plus failing finalizer: the handler failure stays
    // primary (kind/message/exit code verbatim) and every finalizer runs.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_finally::HOOK);
        hooks.register(hooks::finally_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_failing_leaf::COMMAND)
        .unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    let error = returned_result(outcome).unwrap_err();
    assert_eq!(error.message(), "handler failed");
    assert_eq!(error.exit_code(), 2);
    assert_eq!(take_calls(), ["handler", "finally_a", "failing_finally"]);

    // F. Async success with mixed finalizer modes in reverse order, handler
    // async: registration async_a, sync_a, async_b runs async_b, sync_a,
    // async_a after the handler.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_finally_a::HOOK);
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::async_finally_b::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
    assert_eq!(returned(outcome), "async-result");
    assert_eq!(
        take_calls(),
        ["handler", "async_finally_b", "finally_a", "async_finally_a"]
    );

    // G. Async failed handler: finally hooks run in reverse order and the
    // primary failure is preserved.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_finally_a::HOOK);
        hooks.register(hooks::finally_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_failing_leaf::COMMAND)
        .unwrap();
    let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
    let error = returned_result(outcome).unwrap_err();
    assert_eq!(error.message(), "async handler failed");
    assert_eq!(error.exit_code(), 1);
    assert_eq!(take_calls(), ["handler", "finally_a", "async_finally_a"]);

    // H. Async path with failing async and sync finalizers: remaining
    // finalizers still run in reverse order and the successful primary
    // result is preserved.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::failing_async_finally::HOOK);
        hooks.register(hooks::failing_finally::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
    assert_eq!(returned(outcome), "async-result");
    assert_eq!(
        take_calls(),
        [
            "handler",
            "failing_finally",
            "failing_async_finally",
            "finally_a"
        ]
    );

    // I. The sync path never polls an async finalizer: sync finalizers
    // still run in reverse order around the skipped entry and the primary
    // result is preserved.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::async_finally_a::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler", "finally_c", "finally_a"]);

    // J. Sync before-hook failure: the handler and after hooks never run,
    // the finally hooks still finalize in reverse order, and the before
    // failure stays primary verbatim.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_before::HOOK);
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let error = execute_root(&app, None, ["tool"]).unwrap_err();
    assert_eq!(error.message(), "before hook failed");
    assert_eq!(error.exit_code(), 1);
    assert_eq!(take_calls(), ["failing_before", "finally_c", "finally_a"]);

    // K. Async before-hook failure on the async path: same finalization,
    // mixed finalizer modes in reverse order.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_failing_before::HOOK);
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::async_finally_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    let error = complete(execute_root_async(&app, None, ["tool"])).unwrap_err();
    assert_eq!(error.message(), "async before hook failed");
    assert_eq!(
        take_calls(),
        ["async_failing_before", "async_finally_a", "finally_a"]
    );

    // L. An asynchronous before hook is rejected unpolled on the sync path;
    // that rejection is a before-hook failure, so sync finalizers still run.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_before_ok::HOOK);
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let error = execute_root(&app, None, ["tool"]).unwrap_err();
    assert!(
        error
            .message()
            .contains("asynchronous before hook 'async_before_ok'"),
        "unexpected error: {}",
        error.message()
    );
    assert_eq!(take_calls(), ["finally_c", "finally_a"]);

    // M. Help and version stay display-only on both paths: no finally hooks.
    let set = Hooks::compose(|hooks| hooks.register(hooks::finally_a::HOOK)).unwrap();
    let app = Application::new("tool")
        .version("1.0")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let help = execute_root(&app, Some("1.0"), ["tool", "--help"]).unwrap();
    assert!(matches!(help, SyncOutcome::Display(_)));
    let outcome = complete(execute_root_async(&app, Some("1.0"), ["tool", "--help"])).unwrap();
    assert!(matches!(outcome, SyncOutcome::Display(_)));
    let version = execute_root(&app, Some("1.0"), ["tool", "--version"]).unwrap();
    assert!(matches!(version, SyncOutcome::Display(text) if text.contains("1.0")));
    assert_eq!(take_calls(), Vec::<String>::new());

    // N. Nested executors receive the same set and reverse-order contract.
    let commands = Commands::compose(|commands| {
        commands.register(sync_leaf::COMMAND);
        commands.register(async_leaf::COMMAND);
    })
    .unwrap();

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let outcome = execute_nested(
        "tool",
        &commands,
        &[],
        None,
        Some(&set),
        None,
        ["tool", "sync-leaf"],
    )
    .unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler", "finally_c", "finally_a"]);

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_finally_a::HOOK);
        hooks.register(hooks::finally_a::HOOK);
    })
    .unwrap();
    let outcome = complete(execute_nested_async(
        "tool",
        &commands,
        &[],
        None,
        Some(&set),
        None,
        ["tool", "async-leaf"],
    ))
    .unwrap();
    assert_eq!(returned(outcome), "async-result");
    assert_eq!(take_calls(), ["handler", "finally_a", "async_finally_a"]);

    // O. No hooks supplied: the handler runs exactly as before.
    let app = Application::new("tool").root(sync_leaf::COMMAND).unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler"]);
}
