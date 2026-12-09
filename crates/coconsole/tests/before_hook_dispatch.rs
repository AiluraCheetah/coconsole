//! Before-hook dispatch for #206: registration order, failure at each hook
//! position, handler boundary, and the sync/async mode contract, exercised
//! end-to-end through composed applications and the nested executors.
//!
//! One sequential test owns the recording static so scenarios cannot race.

use std::{
    sync::Mutex,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

use coconsole::__internal::{
    SyncOutcome, execute_nested, execute_nested_async, execute_root, execute_root_async,
};
use coconsole::{Application, Commands, FrozenServices, Hooks, Services, command};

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
    pub fn sync_ok_a() -> Result<(), CommandError> {
        record("sync_a");
        Ok(())
    }

    #[before]
    pub fn sync_ok_b(config: String) -> Result<(), CommandError> {
        record(format!("sync_b:{config}"));
        Ok(())
    }

    #[before]
    pub async fn async_ok_a() -> Result<(), CommandError> {
        record("async_a");
        Ok(())
    }

    #[before]
    pub async fn async_ok_b() -> Result<(), CommandError> {
        record("async_b");
        Ok(())
    }

    #[before]
    pub fn failing() -> Result<(), CommandError> {
        record("failing");
        Err(CommandError::general("before hook failed"))
    }

    #[before]
    pub async fn failing_async() -> Result<(), CommandError> {
        record("failing_async");
        Err(CommandError::invalid_usage("async before hook failed"))
    }

    #[after]
    pub fn observe() -> Result<(), CommandError> {
        record("after");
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

#[test]
fn before_hook_dispatch_contract() {
    // A. Sync success: registration order, service injection, handler last;
    // the registered after hook runs after the handler (#207) and the
    // registered finally hook finalizes last (#208).
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_ok_a::HOOK);
        hooks.register(hooks::observe::HOOK);
        hooks.register(hooks::sync_ok_b::HOOK);
        hooks.register(hooks::cleanup::HOOK);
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
        ["sync_a", "sync_b:ready", "handler", "after", "finally"]
    );

    // B. Failure at the first position: later hooks and the handler never run,
    // and the hook error is the primary failure verbatim.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing::HOOK);
        hooks.register(hooks::sync_ok_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let error = execute_root(&app, None, ["tool"]).unwrap_err();
    assert_eq!(error.message(), "before hook failed");
    assert_eq!(error.exit_code(), 1);
    assert_eq!(take_calls(), ["failing"]);

    // C. Failure at a middle position.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_ok_a::HOOK);
        hooks.register(hooks::failing::HOOK);
        hooks.register(hooks::sync_ok_b::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .services(registry())
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let error = execute_root(&app, None, ["tool"]).unwrap_err();
    assert_eq!(error.message(), "before hook failed");
    assert_eq!(take_calls(), ["sync_a", "failing"]);

    // D. Failure at the last position: every earlier hook ran, handler did not.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_ok_a::HOOK);
        hooks.register(hooks::sync_ok_b::HOOK);
        hooks.register(hooks::failing::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .services(registry())
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let error = execute_root(&app, None, ["tool"]).unwrap_err();
    assert_eq!(error.message(), "before hook failed");
    assert_eq!(take_calls(), ["sync_a", "sync_b:ready", "failing"]);

    // E. Async success with mixed hook modes beats ordering, handler async.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_ok_a::HOOK);
        hooks.register(hooks::sync_ok_a::HOOK);
        hooks.register(hooks::async_ok_b::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
    assert_eq!(returned(outcome), "async-result");
    assert_eq!(take_calls(), ["async_a", "sync_a", "async_b", "handler"]);

    // F. Async failure at a middle position preserves kind/message verbatim
    // (invalid_usage) and stops later hooks and the handler.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_ok_a::HOOK);
        hooks.register(hooks::failing_async::HOOK);
        hooks.register(hooks::sync_ok_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    let error = complete(execute_root_async(&app, None, ["tool"])).unwrap_err();
    assert_eq!(error.message(), "async before hook failed");
    assert_eq!(error.exit_code(), 2);
    assert_eq!(take_calls(), ["async_a", "failing_async"]);

    // G. The sync path never polls an async before hook: earlier sync hooks
    // run, the async hook is rejected by name, handler does not run.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_ok_a::HOOK);
        hooks.register(hooks::async_ok_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let error = execute_root(&app, None, ["tool"]).unwrap_err();
    assert!(
        error.message().contains("async_ok_a"),
        "unexpected error: {}",
        error.message()
    );
    assert!(
        error.message().contains("synchronous"),
        "unexpected error: {}",
        error.message()
    );
    assert_eq!(error.exit_code(), 1);
    assert_eq!(take_calls(), ["sync_a"]);

    // G2. Async before hook first on the sync path: nothing runs at all.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_ok_a::HOOK);
        hooks.register(hooks::sync_ok_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let error = execute_root(&app, None, ["tool"]).unwrap_err();
    assert!(error.message().contains("async_ok_a"));
    assert_eq!(take_calls(), Vec::<String>::new());

    // H. Async entry point with a synchronous handler: the async before hook
    // is polled and the sync hooks/handler run inline, same contract.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_ok_a::HOOK);
        hooks.register(hooks::sync_ok_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["async_a", "sync_a", "handler"]);

    // I. Help and version stay display-only: no hooks run, no services are
    // constructed through hook adapters.
    let set = Hooks::compose(|hooks| hooks.register(hooks::sync_ok_a::HOOK)).unwrap();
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

    // J. Nested executors receive the same set and contract.
    let commands = Commands::compose(|commands| {
        commands.register(sync_leaf::COMMAND);
        commands.register(async_leaf::COMMAND);
    })
    .unwrap();

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_ok_a::HOOK);
        hooks.register(hooks::sync_ok_b::HOOK);
    })
    .unwrap();
    let outcome = execute_nested(
        "tool",
        &commands,
        &[],
        Some(&registry()),
        Some(&set),
        None,
        ["tool", "sync-leaf"],
    )
    .unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["sync_a", "sync_b:ready", "handler"]);

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_ok_a::HOOK);
        hooks.register(hooks::sync_ok_a::HOOK);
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
    assert_eq!(take_calls(), ["async_a", "sync_a", "handler"]);

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_ok_a::HOOK);
        hooks.register(hooks::failing::HOOK);
    })
    .unwrap();
    let error = execute_nested(
        "tool",
        &commands,
        &[],
        None,
        Some(&set),
        None,
        ["tool", "sync-leaf"],
    )
    .unwrap_err();
    assert_eq!(error.message(), "before hook failed");
    assert_eq!(take_calls(), ["sync_a", "failing"]);

    // K. No hooks supplied: the handler runs exactly as before.
    let app = Application::new("tool").root(sync_leaf::COMMAND).unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler"]);
}
