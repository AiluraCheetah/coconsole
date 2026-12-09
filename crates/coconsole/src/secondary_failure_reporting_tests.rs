//! Secondary-failure reporting for #209: after/finally hook failures are
//! retained verbatim (phase + error) in deterministic execution order —
//! after failures first (reverse registration order), then finally
//! failures (reverse registration order) — without ever replacing the
//! primary outcome. The crate-internal `*_full` executors retain them
//! for the application paths; the plain `execute_*` entry points keep
//! their pre-#209 signatures.
//!
//! One sequential test owns the recording static so scenarios cannot race.

use std::{
    sync::Mutex,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

use coconsole_core::outcome::CommandResult;

use crate::execution::{
    SyncOutcome, execute_nested_full, execute_root, execute_root_async_full, execute_root_full,
};
use crate::{
    Application, CommandError, Commands, Hooks, LifecyclePhase, SecondaryFailure, command,
};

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

fn reported(failures: &[SecondaryFailure]) -> Vec<(LifecyclePhase, String)> {
    failures
        .iter()
        .map(|failure| (failure.phase(), failure.error().message().to_string()))
        .collect()
}

mod hooks {
    use crate::{CommandError, after, before, finally};

    use super::record;

    #[before]
    pub fn failing_before() -> Result<(), CommandError> {
        record("failing_before");
        Err(CommandError::general("before hook failed"))
    }

    #[after]
    pub fn failing_after_one() -> Result<(), CommandError> {
        record("failing_after_one");
        Err(CommandError::general("after one failed"))
    }

    #[after]
    pub fn failing_after_two() -> Result<(), CommandError> {
        record("failing_after_two");
        Err(CommandError::invalid_usage("after two failed"))
    }

    #[after]
    pub async fn failing_async_after() -> Result<(), CommandError> {
        record("failing_async_after");
        Err(CommandError::general("async after failed"))
    }

    #[finally]
    pub fn failing_finally_one() -> Result<(), CommandError> {
        record("failing_finally_one");
        Err(CommandError::general("finally one failed"))
    }

    #[finally]
    pub fn failing_finally_two() -> Result<(), CommandError> {
        record("failing_finally_two");
        Err(CommandError::custom(7, "finally two failed"))
    }

    #[finally]
    pub async fn failing_async_finally() -> Result<(), CommandError> {
        record("failing_async_finally");
        Err(CommandError::general("async finally failed"))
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
fn sync_injected_leaf(config: String) -> String {
    record("handler");
    config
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
fn secondary_failure_reporting_contract() {
    // A. Sync success with two failing after hooks and two failing
    // finalizers: the primary stays Ok and secondaries are retained in
    // execution order (after reverse registration, then finally reverse
    // registration), each with its phase and error verbatim.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_after_one::HOOK);
        hooks.register(hooks::failing_after_two::HOOK);
        hooks.register(hooks::failing_finally_one::HOOK);
        hooks.register(hooks::failing_finally_two::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let (primary, secondary) = execute_root_full(&app, None, ["tool"]);
    assert_eq!(
        reported(&secondary),
        [
            (LifecyclePhase::After, "after two failed".to_string()),
            (LifecyclePhase::After, "after one failed".to_string()),
            (LifecyclePhase::Finally, "finally two failed".to_string()),
            (LifecyclePhase::Finally, "finally one failed".to_string()),
        ]
    );
    assert_eq!(secondary[0].error().exit_code(), 2);
    assert_eq!(secondary[2].error().exit_code(), 7);
    assert_eq!(returned(primary.unwrap()), "sync-result");
    assert_eq!(
        take_calls(),
        [
            "handler",
            "failing_after_two",
            "failing_after_one",
            "failing_finally_two",
            "failing_finally_one",
        ]
    );

    // B. Failed handler (boxed result) plus a failing after hook and a
    // failing finalizer: the handler failure stays primary verbatim and
    // both secondaries follow in deterministic order.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_after_one::HOOK);
        hooks.register(hooks::failing_finally_one::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_failing_leaf::COMMAND)
        .unwrap();
    let (primary, secondary) = execute_root_full(&app, None, ["tool"]);
    let error = returned_result(primary.unwrap()).unwrap_err();
    assert_eq!(error.message(), "handler failed");
    assert_eq!(error.exit_code(), 2);
    assert_eq!(
        reported(&secondary),
        [
            (LifecyclePhase::After, "after one failed".to_string()),
            (LifecyclePhase::Finally, "finally one failed".to_string()),
        ]
    );
    assert_eq!(
        take_calls(),
        ["handler", "failing_after_one", "failing_finally_one"]
    );

    // C. Before-hook failure: no handler outcome exists, so no after
    // hooks run; the before failure stays primary and the failing
    // finalizer is the only secondary.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_before::HOOK);
        hooks.register(hooks::failing_after_one::HOOK);
        hooks.register(hooks::failing_finally_one::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let (primary, secondary) = execute_root_full(&app, None, ["tool"]);
    let error = primary.unwrap_err();
    assert_eq!(error.message(), "before hook failed");
    assert_eq!(error.exit_code(), 1);
    assert_eq!(
        reported(&secondary),
        [(LifecyclePhase::Finally, "finally one failed".to_string()),]
    );
    assert_eq!(take_calls(), ["failing_before", "failing_finally_one"]);

    // D. Adapter failure (missing registry): the handler body never ran,
    // the adapter error stays primary, and after/finally secondaries
    // follow in order.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_after_one::HOOK);
        hooks.register(hooks::failing_finally_one::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_injected_leaf::COMMAND)
        .unwrap();
    let (primary, secondary) = execute_root_full(&app, None, ["tool"]);
    let error = primary.unwrap_err();
    assert!(
        error.message().contains("no frozen service registry"),
        "unexpected error: {}",
        error.message()
    );
    assert_eq!(
        reported(&secondary),
        [
            (LifecyclePhase::After, "after one failed".to_string()),
            (LifecyclePhase::Finally, "finally one failed".to_string()),
        ]
    );
    assert_eq!(take_calls(), ["failing_after_one", "failing_finally_one"]);

    // E. Async path with mixed hook modes: failing async after, then
    // failing finally hooks in reverse registration order (async
    // registered first here, so it runs last).
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_async_finally::HOOK);
        hooks.register(hooks::failing_finally_one::HOOK);
        hooks.register(hooks::failing_async_after::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    let (primary, secondary) = complete(execute_root_async_full(&app, None, ["tool"]));
    assert_eq!(
        reported(&secondary),
        [
            (LifecyclePhase::After, "async after failed".to_string()),
            (LifecyclePhase::Finally, "finally one failed".to_string()),
            (LifecyclePhase::Finally, "async finally failed".to_string()),
        ]
    );
    assert_eq!(returned(primary.unwrap()), "async-result");
    assert_eq!(
        take_calls(),
        [
            "handler",
            "failing_async_after",
            "failing_finally_one",
            "failing_async_finally",
        ]
    );

    // F. Nested executors report the same deterministic secondaries.
    let commands = Commands::compose(|commands| {
        commands.register(sync_leaf::COMMAND);
    })
    .unwrap();
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_finally_one::HOOK);
        hooks.register(hooks::failing_finally_two::HOOK);
    })
    .unwrap();
    let (primary, secondary) = execute_nested_full(
        "tool",
        &commands,
        &[],
        None,
        Some(&set),
        None,
        ["tool", "sync-leaf"],
    );
    assert_eq!(
        reported(&secondary),
        [
            (LifecyclePhase::Finally, "finally two failed".to_string()),
            (LifecyclePhase::Finally, "finally one failed".to_string()),
        ]
    );
    assert_eq!(returned(primary.unwrap()), "sync-result");
    assert_eq!(
        take_calls(),
        ["handler", "failing_finally_two", "failing_finally_one"]
    );

    // G. Help stays display-only and reports no secondaries.
    let set = Hooks::compose(|hooks| hooks.register(hooks::failing_finally_one::HOOK)).unwrap();
    let app = Application::new("tool")
        .version("1.0")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let (primary, secondary) = execute_root_full(&app, Some("1.0"), ["tool", "--help"]);
    assert!(matches!(primary.unwrap(), SyncOutcome::Display(_)));
    assert!(secondary.is_empty());
    assert_eq!(take_calls(), Vec::<String>::new());

    // H. Previous behavior preserved: the plain executor keeps its
    // pre-#209 signature and primary outcome (Ok with the returned
    // value) even when finalizers fail.
    let set = Hooks::compose(|hooks| hooks.register(hooks::failing_finally_one::HOOK)).unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler", "failing_finally_one"]);
}
