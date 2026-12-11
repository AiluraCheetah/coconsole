//! The dispatch-level phase contract, observed on the context the
//! dispatcher owns: every successful before hook advances
//! `Before -> Handler`, reaching an adapter then advances
//! `Handler -> After` for success and handler failure alike, and
//! every initiated path — no adapter, a failed global binding, or a
//! failed before hook included — ends at `Finally`.

use super::*;
use std::any::Any;

use coconsole_container::FrozenServices;

use crate::console::surface_dropped_diagnostics;
use crate::core_contracts::command::ExecutionMode;
use crate::core_contracts::error::CommandError;
use crate::core_contracts::lifecycle::CancellationToken;
use crate::core_contracts::lifecycle::ExecutionContext;
use crate::core_contracts::lifecycle::LifecyclePhase;
use crate::dispatch::{AsyncDispatch, SyncDispatch, invoke, invoke_async};
use crate::machine_error::MachineDiagnostic;
use crate::parser::Invocation;
use crate::text_output::OutputMode;
use std::pin::Pin;

use coconsole_test_support::complete;

fn ok_sync(
    _input: &Invocation,
    _bound: Option<Box<dyn Any>>,
    _services: Option<&FrozenServices>,
    _cancellation: CancellationToken,
    _output_mode: OutputMode,
) -> Result<Box<dyn Any>, CommandError> {
    Ok(Box::new("ok"))
}

fn failing_sync(
    _input: &Invocation,
    _bound: Option<Box<dyn Any>>,
    _services: Option<&FrozenServices>,
    _cancellation: CancellationToken,
    _output_mode: OutputMode,
) -> Result<Box<dyn Any>, CommandError> {
    Err(CommandError::general("handler failed"))
}

fn bind_fails(_input: &Invocation) -> Result<Box<dyn Any>, CommandError> {
    Err(CommandError::general("bind failed"))
}

type OkFuture<'a> = Pin<Box<dyn Future<Output = Result<Box<dyn Any>, CommandError>> + Send + 'a>>;

fn ok_async<'a>(
    _input: &'a Invocation,
    _bound: Option<Box<dyn Any>>,
    _services: Option<&'a FrozenServices>,
    _cancellation: CancellationToken,
    _output_mode: OutputMode,
) -> OkFuture<'a> {
    Box::pin(async { Ok::<Box<dyn Any>, CommandError>(Box::new("ok")) })
}

fn sync_dispatch<'a>(
    context: &'a mut ExecutionContext,
    input: &'a Invocation,
    sync_adapter: Option<SyncAdapter>,
) -> SyncDispatch<'a> {
    SyncDispatch {
        context,
        input,
        globals: None,
        services: None,
        hooks: None,
        sync_adapter,
        mode_rejection: None,
        output_mode: OutputMode::Text,
    }
}

fn async_dispatch<'a>(
    context: &'a mut ExecutionContext,
    input: &'a Invocation,
    sync_adapter: Option<SyncAdapter>,
    async_adapter: Option<AsyncAdapter>,
) -> AsyncDispatch<'a> {
    AsyncDispatch {
        context,
        input,
        globals: None,
        services: None,
        hooks: None,
        sync_adapter,
        async_adapter,
        output_mode: OutputMode::Text,
    }
}

fn invocation_context(input: &Invocation, mode: ExecutionMode) -> ExecutionContext {
    generated_invocation_context("tool", input, mode)
}

#[test]
fn sync_success_and_handler_failure_advance_and_finalize() {
    let input = Invocation::default();

    let mut context = invocation_context(&input, ExecutionMode::Sync);
    assert_eq!(context.phase(), LifecyclePhase::Before);
    let outcome = invoke(sync_dispatch(&mut context, &input, Some(ok_sync)))
        .0
        .unwrap();
    assert!(matches!(outcome, SyncOutcome::Returned(_)));
    assert_eq!(context.phase(), LifecyclePhase::Finally);

    let mut context = invocation_context(&input, ExecutionMode::Sync);
    let error = invoke(sync_dispatch(&mut context, &input, Some(failing_sync)))
        .0
        .unwrap_err();
    assert_eq!(error.message(), "handler failed");
    assert_eq!(context.phase(), LifecyclePhase::Finally);
}

#[test]
fn sync_missing_adapter_or_failed_binding_finalizes() {
    let input = Invocation::default();

    let mut context = invocation_context(&input, ExecutionMode::Sync);
    let error = invoke(sync_dispatch(&mut context, &input, None))
        .0
        .unwrap_err();
    assert_eq!(
        error.message(),
        "command `tool` requires an async execution path beyond the minimal sync executor"
    );
    assert_eq!(context.phase(), LifecyclePhase::Finally);

    let flags = generated_globals(&[], bind_fails);
    let mut context = invocation_context(&input, ExecutionMode::Sync);
    let mut failed = sync_dispatch(&mut context, &input, Some(ok_sync));
    failed.globals = Some(&flags);
    let error = invoke(failed).0.unwrap_err();
    assert_eq!(error.message(), "bind failed");
    assert_eq!(context.phase(), LifecyclePhase::Finally);
}

#[test]
fn async_adapter_and_sync_fallback_advance_and_finalize() {
    let input = Invocation::default();

    let mut context = invocation_context(&input, ExecutionMode::Async);
    let outcome = complete(invoke_async(async_dispatch(
        &mut context,
        &input,
        None,
        Some(ok_async),
    )))
    .0
    .unwrap();
    assert!(matches!(outcome, SyncOutcome::Returned(_)));
    assert_eq!(context.phase(), LifecyclePhase::Finally);

    let mut context = invocation_context(&input, ExecutionMode::Async);
    let outcome = complete(invoke_async(async_dispatch(
        &mut context,
        &input,
        Some(ok_sync),
        None,
    )))
    .0
    .unwrap();
    assert!(matches!(outcome, SyncOutcome::Returned(_)));
    assert_eq!(context.phase(), LifecyclePhase::Finally);
}

#[test]
fn async_without_adapter_finalizes() {
    let input = Invocation::default();
    let mut context = invocation_context(&input, ExecutionMode::Async);

    let error = complete(invoke_async(async_dispatch(
        &mut context,
        &input,
        None,
        None,
    )))
    .0
    .unwrap_err();
    assert_eq!(
        error.message(),
        "command requires an execution path beyond the minimal async executor"
    );
    assert_eq!(context.phase(), LifecyclePhase::Finally);
}

mod failing_hooks {
    use crate::{CommandError, before};

    #[before]
    pub fn boom() -> Result<(), CommandError> {
        Err(CommandError::general("sync before hook failed"))
    }

    #[before]
    pub async fn boom_async() -> Result<(), CommandError> {
        Err(CommandError::general("async before hook failed"))
    }
}

#[test]
fn before_hook_failure_finalizes_and_skips_handler() {
    use crate::Hooks;

    let input = Invocation::default();

    // Sync: the hook error is primary; the handler error would read
    // "handler failed" if the adapter had run.
    let set = Hooks::compose(|hooks| hooks.register(failing_hooks::boom::HOOK)).unwrap();
    let mut context = invocation_context(&input, ExecutionMode::Sync);
    let mut sync_case = sync_dispatch(&mut context, &input, Some(failing_sync));
    sync_case.hooks = Some(&set);
    let error = invoke(sync_case).0.unwrap_err();
    assert_eq!(error.message(), "sync before hook failed");
    assert_eq!(context.phase(), LifecyclePhase::Finally);

    // Async: same boundary through the awaited hook runner.
    let set = Hooks::compose(|hooks| hooks.register(failing_hooks::boom_async::HOOK)).unwrap();
    let mut context = invocation_context(&input, ExecutionMode::Async);
    let mut async_case = async_dispatch(&mut context, &input, Some(failing_sync), None);
    async_case.hooks = Some(&set);
    let error = complete(invoke_async(async_case)).0.unwrap_err();
    assert_eq!(error.message(), "async before hook failed");
    assert_eq!(context.phase(), LifecyclePhase::Finally);
}

#[test]
fn dropped_diagnostics_surface_as_terminated_lines() {
    // The non-rendering public
    // executors discard the _full tuple's diagnostics element, so
    // surface_dropped_diagnostics writes them as plain terminated
    // lines — the pre-capture write-through visibility — instead
    // of silently losing captured handler messages.
    use crate::console::MessageLevel;

    let diagnostics = [
        MachineDiagnostic::new(MessageLevel::Warning, "heads up"),
        MachineDiagnostic::new(MessageLevel::Error, "something else failed"),
    ];
    let mut stderr: Vec<u8> = Vec::new();
    surface_dropped_diagnostics(&mut stderr, &diagnostics);
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "heads up\nsomething else failed\n"
    );

    // Nothing captured (text mode) surfaces nothing.
    let mut stderr: Vec<u8> = Vec::new();
    surface_dropped_diagnostics(&mut stderr, &[]);
    assert!(stderr.is_empty());
}

mod secondary_failure;

#[cfg(feature = "tokio")]
mod secondary_failure_tokio;
