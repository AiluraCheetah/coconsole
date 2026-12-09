//! Durable verifier regression probes for #208 (finally-hook dispatch).
//!
//! Derived from S1-S7 of `odd/tasks/finally-hook-dispatch.md`, beyond the
//! writer's tests: interleaved hook kinds with a failing finalizer in the
//! middle (S2, S4), before-hook failures with an unpolled async finalizer
//! (S3, S7), display and parse paths running no hooks (S7), missing-adapter
//! rejection of a real asynchronous command through the sync executor
//! (S1, S7), a handler failure preserved across multiple finalizer
//! failures (S4), service resolution failure inside a finalizer (S6, S7),
//! and synchronous fallback in the nested async executor (S1).

use std::{
    cell::RefCell,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

use coconsole::__internal::{
    CommandResult, SyncOutcome, execute_nested_async, execute_root, execute_root_async,
};
use coconsole::{Application, CommandError, Commands, FrozenServices, Hooks, Services, command};

thread_local! {
    static CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn record(value: impl Into<String>) {
    CALLS.with(|calls| calls.borrow_mut().push(value.into()));
}

fn take_calls() -> Vec<String> {
    CALLS.with(|calls| core::mem::take(&mut *calls.borrow_mut()))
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
                assert!(Instant::now() < deadline, "future did not complete");
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

mod hooks {
    use coconsole::{CommandError, after, before, finally, service};

    use super::record;

    #[service]
    pub fn token() -> String {
        "tok".to_string()
    }

    #[before]
    pub fn before_ok() -> Result<(), CommandError> {
        record("before_ok");
        Ok(())
    }

    #[before]
    pub fn before_fail() -> Result<(), CommandError> {
        record("before_fail");
        Err(CommandError::general("before boom"))
    }

    #[before]
    pub async fn async_before() -> Result<(), CommandError> {
        record("async_before");
        Ok(())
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

    #[finally]
    pub fn fin_a() -> Result<(), CommandError> {
        record("fin_a");
        Ok(())
    }

    #[finally]
    pub fn fin_b() -> Result<(), CommandError> {
        record("fin_b");
        Ok(())
    }

    #[finally]
    pub fn fin_fail() -> Result<(), CommandError> {
        record("fin_fail");
        Err(CommandError::general("finalizer boom"))
    }

    #[finally]
    pub async fn async_fin_fail() -> Result<(), CommandError> {
        record("async_fin_fail");
        Err(CommandError::general("async finalizer boom"))
    }

    #[finally]
    pub fn fin_token(token: String) -> Result<(), CommandError> {
        record(format!("fin_token:{token}"));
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

#[command]
async fn failing_async_leaf() -> CommandResult<String> {
    record("handler");
    Err(CommandError::general("async handler boom"))
}

fn registry() -> FrozenServices {
    let mut services = Services::new();
    services.register(hooks::token::SERVICE).unwrap();
    services.freeze()
}

fn returned(outcome: SyncOutcome) -> String {
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected handler result")
    };
    *value.downcast::<String>().unwrap()
}

fn returned_result(outcome: SyncOutcome) -> Result<String, CommandError> {
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected handler result")
    };
    *value.downcast::<CommandResult<String>>().unwrap()
}

#[test]
fn interleaved_reverse_order_with_failing_finalizer_in_the_middle() {
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::fin_a::HOOK);
        hooks.register(hooks::before_ok::HOOK);
        hooks.register(hooks::fin_fail::HOOK);
        hooks.register(hooks::after_b::HOOK);
        hooks.register(hooks::fin_b::HOOK);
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
            "before_ok",
            "handler",
            "after_b",
            "after_a",
            "fin_b",
            "fin_fail",
            "fin_a"
        ]
    );
}

#[test]
fn before_failure_finalizes_and_async_finally_is_unpolled() {
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::before_fail::HOOK);
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::fin_a::HOOK);
        hooks.register(hooks::fin_b::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let error = execute_root(&app, None, ["tool"]).unwrap_err();
    assert_eq!(error.message(), "before boom");
    assert_eq!(take_calls(), ["before_fail", "fin_b", "fin_a"]);

    // An asynchronous before hook is rejected unpolled on the sync path;
    // that rejection still finalizes the sync hooks and never polls async.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_before::HOOK);
        hooks.register(hooks::fin_a::HOOK);
        hooks.register(hooks::async_fin_fail::HOOK);
        hooks.register(hooks::fin_b::HOOK);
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
            .contains("asynchronous before hook 'async_before'"),
        "unexpected error: {}",
        error.message()
    );
    assert_eq!(take_calls(), ["fin_b", "fin_a"]);
}

#[test]
fn display_and_parse_paths_run_no_hooks() {
    let set = Hooks::compose(|hooks| hooks.register(hooks::fin_a::HOOK)).unwrap();
    let app = Application::new("tool")
        .version("1.0")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    assert!(matches!(
        execute_root(&app, Some("1.0"), ["tool", "--help"]).unwrap(),
        SyncOutcome::Display(_)
    ));
    assert!(matches!(
        execute_root(&app, Some("1.0"), ["tool", "--version"]).unwrap(),
        SyncOutcome::Display(_)
    ));
    assert!(matches!(
        complete(execute_root_async(&app, Some("1.0"), ["tool", "--help"])).unwrap(),
        SyncOutcome::Display(_)
    ));
    assert!(execute_root(&app, None, ["tool", "--bogus"]).is_err());
    assert!(execute_root(&app, None, ["tool", "unexpected"]).is_err());
    assert_eq!(take_calls(), Vec::<String>::new());
}

#[test]
fn sync_executor_rejects_async_command_after_finalizing() {
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::fin_a::HOOK);
        hooks.register(hooks::fin_b::HOOK);
        hooks.register(hooks::async_fin_fail::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    let error = execute_root(&app, None, ["tool"]).unwrap_err();
    assert!(
        error.message().contains("minimal sync executor"),
        "unexpected error: {}",
        error.message()
    );
    assert_eq!(take_calls(), ["fin_b", "fin_a"]);
}

#[test]
fn async_handler_failure_preserved_across_multiple_finalizer_failures() {
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::fin_a::HOOK);
        hooks.register(hooks::fin_fail::HOOK);
        hooks.register(hooks::async_fin_fail::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(failing_async_leaf::COMMAND)
        .unwrap();
    let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
    let error = returned_result(outcome).unwrap_err();
    assert_eq!(error.message(), "async handler boom");
    assert_eq!(error.exit_code(), 1);
    assert_eq!(
        take_calls(),
        ["handler", "async_fin_fail", "fin_fail", "fin_a"]
    );
}

#[test]
fn finalizer_service_resolution_failure_keeps_primary_and_remaining_finalizers() {
    // The injected service reaches the finalizer when the registry exists.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::fin_a::HOOK);
        hooks.register(hooks::fin_token::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .services(registry())
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    assert_eq!(
        returned(execute_root(&app, None, ["tool"]).unwrap()),
        "sync-result"
    );
    assert_eq!(take_calls(), ["handler", "fin_token:tok", "fin_a"]);

    // Without a registry the injected finalizer fails to resolve; the
    // primary success and the remaining finalizer are unchanged.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::fin_a::HOOK);
        hooks.register(hooks::fin_token::HOOK);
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
    assert_eq!(take_calls(), ["handler", "fin_a"]);
}

#[test]
fn nested_async_sync_fallback_finalizes() {
    let commands = Commands::compose(|commands| {
        commands.register(sync_leaf::COMMAND);
    })
    .unwrap();
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::fin_a::HOOK);
        hooks.register(hooks::async_fin_fail::HOOK);
    })
    .unwrap();
    let outcome = complete(execute_nested_async(
        "tool",
        &commands,
        &[],
        None,
        Some(&set),
        None,
        ["tool", "sync-leaf"],
    ))
    .unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler", "async_fin_fail", "fin_a"]);
}
