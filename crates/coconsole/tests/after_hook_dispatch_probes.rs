//! Independent verifier probes for #207 after-hook dispatch, covering paths
//! the feature's own tests leave open: empty and finally-only hook sets, a
//! single after hook, interleaved hook kinds, an async before failure, a
//! parser error (no handler outcome), an async after hook on the sync path,
//! a synchronous leaf on the async path, and the nested Tokio executor.

use std::{
    future::Future,
    sync::Mutex,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

use coconsole::__internal::{
    SyncOutcome, execute_nested, execute_nested_async, execute_root, execute_root_async,
};
#[cfg(feature = "tokio")]
use coconsole::__internal::{TokioFlavor, execute_nested_tokio};
use coconsole::{Application, Commands, Hooks, command};

static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn record(value: impl Into<String>) {
    CALLS.lock().unwrap().push(value.into());
}

fn take_calls() -> Vec<String> {
    core::mem::take(&mut *CALLS.lock().unwrap())
}

fn complete<T>(future: impl Future<Output = T>) -> T {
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
    use coconsole::{CommandError, after, before, finally};

    use super::record;

    #[before]
    pub fn pass_a() -> Result<(), CommandError> {
        record("before_a");
        Ok(())
    }

    #[before]
    pub fn pass_b() -> Result<(), CommandError> {
        record("before_b");
        Ok(())
    }

    #[before]
    pub async fn failing_async() -> Result<(), CommandError> {
        record("failing_async_before");
        Err(CommandError::invalid_usage("async before boom"))
    }

    #[after]
    pub fn after_a() -> Result<(), CommandError> {
        record("after_a");
        Ok(())
    }

    #[after]
    pub fn after_b() -> Result<(), CommandError> {
        record("after_b");
        Ok(())
    }

    #[after]
    pub async fn after_async() -> Result<(), CommandError> {
        record("after_async");
        Ok(())
    }

    #[finally]
    pub fn cleanup() -> Result<(), CommandError> {
        record("finally");
        Ok(())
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

fn returned(outcome: SyncOutcome) -> String {
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected handler result")
    };
    *value.downcast::<String>().unwrap()
}

#[test]
fn verifier_after_hook_probes() {
    // A. Empty hook set: handler unchanged.
    let set = Hooks::compose(|_| {}).unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    assert_eq!(
        returned(execute_root(&app, None, ["tool"]).unwrap()),
        "sync-result"
    );
    assert_eq!(take_calls(), ["handler"]);

    // B. Finally-only set: the finally hook runs after the handler (#208).
    let set = Hooks::compose(|hooks| hooks.register(hooks::cleanup::HOOK)).unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    assert_eq!(
        returned(execute_root(&app, None, ["tool"]).unwrap()),
        "sync-result"
    );
    assert_eq!(take_calls(), ["handler", "finally"]);

    // C. Single after hook.
    let set = Hooks::compose(|hooks| hooks.register(hooks::after_a::HOOK)).unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    assert_eq!(
        returned(execute_root(&app, None, ["tool"]).unwrap()),
        "sync-result"
    );
    assert_eq!(take_calls(), ["handler", "after_a"]);

    // D. Interleaved kinds: before hooks keep registration order, after hooks
    // reverse among themselves, and the finally hook runs last (#208).
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::pass_a::HOOK);
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::cleanup::HOOK);
        hooks.register(hooks::after_b::HOOK);
        hooks.register(hooks::pass_b::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    assert_eq!(
        returned(execute_root(&app, None, ["tool"]).unwrap()),
        "sync-result"
    );
    assert_eq!(
        take_calls(),
        [
            "before_a", "before_b", "handler", "after_b", "after_a", "finally"
        ]
    );

    // E. Async before failure on the async path: no handler outcome, so no
    // after hooks; the before error stays primary.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::failing_async::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    let error = complete(execute_root_async(&app, None, ["tool"])).unwrap_err();
    assert_eq!(error.message(), "async before boom");
    assert_eq!(error.exit_code(), 2);
    assert_eq!(take_calls(), ["failing_async_before"]);

    // F. Parser error: no handler outcome, so no after hooks.
    let set = Hooks::compose(|hooks| hooks.register(hooks::after_a::HOOK)).unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let error = execute_root(&app, None, ["tool", "--unknown"]).unwrap_err();
    assert_eq!(error.exit_code(), 2);
    assert!(
        error.message().contains("--unknown"),
        "unexpected: {}",
        error.message()
    );
    assert_eq!(take_calls(), Vec::<String>::new());

    // G. Sync path with only an async after hook: it is never polled (its body
    // would record on first poll) and the primary result is preserved.
    let set = Hooks::compose(|hooks| hooks.register(hooks::after_async::HOOK)).unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    assert_eq!(
        returned(execute_root(&app, None, ["tool"]).unwrap()),
        "sync-result"
    );
    assert_eq!(take_calls(), ["handler"]);

    // H. Async entry point with a synchronous handler: after hooks still run in
    // reverse order with mixed modes.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::after_async::HOOK);
        hooks.register(hooks::after_b::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    assert_eq!(
        returned(complete(execute_root_async(&app, None, ["tool"])).unwrap()),
        "sync-result"
    );
    assert_eq!(
        take_calls(),
        ["handler", "after_b", "after_async", "after_a"]
    );

    // I. Nested executors: reverse order with an interleaved set.
    let commands = Commands::compose(|commands| {
        commands.register(sync_leaf::COMMAND);
        commands.register(async_leaf::COMMAND);
    })
    .unwrap();
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::cleanup::HOOK);
        hooks.register(hooks::after_b::HOOK);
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
    assert_eq!(take_calls(), ["handler", "after_b", "after_a", "finally"]);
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
    assert_eq!(take_calls(), ["handler", "after_b", "after_a", "finally"]);

    // J. Nested Tokio executor: same reverse-order contract (#207 gap).
    #[cfg(feature = "tokio")]
    {
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::after_a::HOOK);
            hooks.register(hooks::after_async::HOOK);
            hooks.register(hooks::after_b::HOOK);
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
        assert_eq!(
            take_calls(),
            ["handler", "after_b", "after_async", "after_a"]
        );
    }
}
