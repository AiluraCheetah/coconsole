//! Secondary-failure reporting on the framework-owned Tokio path:
//! the Tokio executor applies the same precedence and deterministic
//! order as the synchronous and caller-polled async paths — after
//! failures first (reverse registration order), then finally failures
//! (reverse registration order) — without replacing the primary outcome.

use std::sync::Mutex;

use crate::execution::SyncOutcome;
use crate::{Application, Hooks, LifecyclePhase, command};

static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn record(value: impl Into<String>) {
    CALLS.lock().unwrap().push(value.into());
}

fn take_calls() -> Vec<String> {
    core::mem::take(&mut *CALLS.lock().unwrap())
}

mod hooks {
    use crate::{CommandError, after, before, finally};

    use super::record;

    #[before]
    pub async fn failing_before() -> Result<(), CommandError> {
        record("failing_before");
        Err(CommandError::general("tokio before hook failed"))
    }

    #[after]
    pub fn failing_after() -> Result<(), CommandError> {
        record("failing_after");
        Err(CommandError::general("tokio after hook failed"))
    }

    #[finally]
    pub fn failing_sync_finally() -> Result<(), CommandError> {
        record("failing_sync_finally");
        Err(CommandError::general("tokio sync finally failed"))
    }

    #[finally]
    pub async fn failing_async_finally() -> Result<(), CommandError> {
        record("failing_async_finally");
        Err(CommandError::invalid_usage("tokio async finally failed"))
    }
}

#[command]
async fn leaf() -> String {
    record("handler");
    "tokio-result".to_string()
}

fn returned(outcome: SyncOutcome) -> String {
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected handler result")
    };
    *value.downcast::<String>().unwrap()
}

#[test]
fn tokio_path_retains_secondaries_in_deterministic_order() {
    // Registration: failing sync finally, failing async finally, failing
    // after. Execution: handler, after (reverse), finally async then
    // finally sync (reverse). The success primary is preserved and the
    // secondaries follow in that exact order.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_sync_finally::HOOK);
        hooks.register(hooks::failing_async_finally::HOOK);
        hooks.register(hooks::failing_after::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(leaf::COMMAND)
        .unwrap();
    let (primary, secondary, _mode, _diagnostics) = app.execute_tokio_full(None, None, ["tool"]);
    let reported: Vec<(LifecyclePhase, String)> = secondary
        .iter()
        .map(|failure| (failure.phase(), failure.error().message().to_string()))
        .collect();
    assert_eq!(returned(primary.unwrap()), "tokio-result");
    assert_eq!(
        reported,
        [
            (LifecyclePhase::After, "tokio after hook failed".to_string()),
            (
                LifecyclePhase::Finally,
                "tokio async finally failed".to_string()
            ),
            (
                LifecyclePhase::Finally,
                "tokio sync finally failed".to_string()
            ),
        ]
    );
    assert_eq!(
        take_calls(),
        [
            "handler",
            "failing_after",
            "failing_async_finally",
            "failing_sync_finally",
        ]
    );

    // A before-hook failure stays primary; the failing finalizer is the
    // only secondary and no after hook runs.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_before::HOOK);
        hooks.register(hooks::failing_after::HOOK);
        hooks.register(hooks::failing_sync_finally::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(leaf::COMMAND)
        .unwrap();
    let (primary, secondary, _mode, _diagnostics) = app.execute_tokio_full(None, None, ["tool"]);
    let error = primary.unwrap_err();
    assert_eq!(error.message(), "tokio before hook failed");
    assert_eq!(secondary.len(), 1);
    assert_eq!(secondary[0].phase(), LifecyclePhase::Finally);
    assert_eq!(secondary[0].error().message(), "tokio sync finally failed");
    assert_eq!(take_calls(), ["failing_before", "failing_sync_finally"]);
}

#[cfg(not(feature = "tokio-multithread"))]
#[test]
fn tokio_refusal_keeps_the_resolved_machine_mode() {
    use crate::execution::{TokioFlavor, TreeExec};
    use crate::{Commands, OutputMode};

    let commands = Commands::compose(|commands| {
        commands.register(leaf::COMMAND);
    })
    .unwrap();
    let (primary, _secondary, mode, _diagnostics) = TreeExec::new(
        "tool",
        &commands,
        &[],
        None,
        None,
        None,
        None,
        Some(OutputMode::Machine),
    )
    .exec_tokio(TokioFlavor::MultiThread, ["tool", "leaf"]);
    assert!(
        primary.unwrap_err().message().contains("tokio-multithread"),
        "expected the multithread refusal"
    );
    assert_eq!(mode, OutputMode::Machine);
}
