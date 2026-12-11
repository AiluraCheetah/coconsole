//! Entry-point and no-outcome boundaries for after-hook dispatch:
//! the `CommandApplication` executors dispatch after hooks exactly
//! like the root/nested executors, and a globals-binding failure
//! produces no handler outcome, so no after hooks run there — but the
//! initiated lifecycle still finalizes. The finally runners
//! also collect every finalizer failure for the reporting contract.

use std::any::Any;
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use crate::core_contracts::command::ExecutionMode;
use crate::core_contracts::lifecycle::{CancellationToken, HookMetadata, LifecyclePhase};
use crate::core_contracts::metadata::{
    CommandIdentity, CommandMetadata, CommandName, SchemaVersion,
};
use coconsole_test_support::complete;

use super::*;
use crate::Commands;
use crate::commands::generated_command;
use crate::execution::{TreeExec, generated_globals, generated_invocation_context};
use crate::hooks::{Hooks, SyncHookAdapter, generated_hook};

// Each libtest test runs on its own thread, so a thread-local recorder
// isolates the two tests' recording state without any lock to hold
// across dispatch (the hook adapter records on the dispatching thread).
std::thread_local! {
    static CALLS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

fn record_call(call: &'static str) {
    CALLS.with(|calls| calls.borrow_mut().push(call));
}

fn take_calls() -> Vec<&'static str> {
    CALLS.with(|calls| core::mem::take(&mut *calls.borrow_mut()))
}

fn ok_sync(
    _input: &Invocation,
    _bound: Option<Box<dyn Any>>,
    _services: Option<&FrozenServices>,
    _cancellation: CancellationToken,
    _output_mode: crate::text_output::OutputMode,
) -> Result<Box<dyn Any>, CommandError> {
    Ok(Box::new("ok"))
}

fn bind_fails(_input: &Invocation) -> Result<Box<dyn Any>, CommandError> {
    Err(CommandError::general("bind failed"))
}

fn record_sync_after(
    _services: Option<&FrozenServices>,
    _cancellation: CancellationToken,
) -> Result<(), CommandError> {
    record_call("sync_after");
    Ok(())
}

fn record_async_after<'a>(
    _services: Option<&'a FrozenServices>,
    _cancellation: CancellationToken,
) -> Pin<Box<dyn Future<Output = Result<(), CommandError>> + Send + 'a>> {
    Box::pin(async {
        record_call("async_after");
        Ok(())
    })
}

fn record_sync_finally(
    _services: Option<&FrozenServices>,
    _cancellation: CancellationToken,
) -> Result<(), CommandError> {
    record_call("sync_finally");
    Ok(())
}

fn failing_sync_finally(
    _services: Option<&FrozenServices>,
    _cancellation: CancellationToken,
) -> Result<(), CommandError> {
    record_call("failing_sync_finally");
    Err(CommandError::general("finally failed"))
}

fn failing_async_finally<'a>(
    _services: Option<&'a FrozenServices>,
    _cancellation: CancellationToken,
) -> Pin<Box<dyn Future<Output = Result<(), CommandError>> + Send + 'a>> {
    Box::pin(async {
        record_call("failing_async_finally");
        Err(CommandError::general("async finally failed"))
    })
}

fn record_sync_finally_b(
    _services: Option<&FrozenServices>,
    _cancellation: CancellationToken,
) -> Result<(), CommandError> {
    record_call("sync_finally_b");
    Ok(())
}

fn read_sync_finally(_: &()) -> HookMetadata<'static> {
    HookMetadata::new("probe_sync_finally", HookKind::Finally)
}

fn read_sync_finally_b(_: &()) -> HookMetadata<'static> {
    HookMetadata::new("probe_sync_finally_b", HookKind::Finally)
}

fn read_failing_sync_finally(_: &()) -> HookMetadata<'static> {
    HookMetadata::new("probe_failing_sync_finally", HookKind::Finally)
}

fn read_failing_sync_finally_2(_: &()) -> HookMetadata<'static> {
    HookMetadata::new("probe_failing_sync_finally_2", HookKind::Finally)
}

fn read_failing_async_finally(_: &()) -> HookMetadata<'static> {
    HookMetadata::new("probe_failing_async_finally", HookKind::Finally)
}

fn read_sync_after(_: &()) -> HookMetadata<'static> {
    HookMetadata::new("probe_sync_after", HookKind::After)
}

fn read_async_after(_: &()) -> HookMetadata<'static> {
    HookMetadata::new("probe_async_after", HookKind::After)
}

fn read_command(_: &()) -> CommandMetadata<'static> {
    const NAME: CommandName<'static> = CommandName::new("entry-leaf");
    CommandMetadata::new(
        CommandIdentity::new(NAME, NAME, &[]),
        SchemaVersion::new(1),
        &[],
    )
}

fn sync_after_set() -> HookSet {
    Hooks::compose(|hooks| {
        hooks.register(generated_hook(
            (),
            read_sync_after,
            Some(record_sync_after as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
    })
    .unwrap()
}

fn entry_commands() -> crate::commands::CommandSet {
    Commands::compose(|commands| {
        commands.register(generated_command((), read_command, Some(ok_sync), None));
    })
    .unwrap()
}

#[test]
fn application_entry_points_dispatch_after_hooks_in_reverse_order() {
    let commands = entry_commands();

    // The CommandApplication::run path (TreeExec::application)
    // dispatches the registered after hook once the handler outcome
    // exists.
    let outcome = TreeExec::application(
        "tool",
        &commands,
        None,
        None,
        Some(&sync_after_set()),
        None,
        None,
    )
    .exec_sync(["tool", "entry-leaf"])
    .0
    .unwrap();
    assert!(matches!(outcome, SyncOutcome::Returned(_)));
    assert_eq!(take_calls(), ["sync_after"]);

    // The run_async path dispatches mixed after hooks in reverse
    // registration order (async registered last runs first).
    let hooks = Hooks::compose(|hooks| {
        hooks.register(generated_hook(
            (),
            read_sync_after,
            Some(record_sync_after as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
        hooks.register(generated_hook(
            (),
            read_async_after,
            None,
            Some(record_async_after),
            ExecutionMode::Async,
        ));
    })
    .unwrap();
    let outcome = complete(
        TreeExec::application("tool", &commands, None, None, Some(&hooks), None, None)
            .exec_async(["tool", "entry-leaf"]),
    )
    .0
    .unwrap();
    assert!(matches!(outcome, SyncOutcome::Returned(_)));
    assert_eq!(take_calls(), ["async_after", "sync_after"]);
}

fn sync_finally_set() -> HookSet {
    Hooks::compose(|hooks| {
        hooks.register(generated_hook(
            (),
            read_sync_finally,
            Some(record_sync_finally as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
    })
    .unwrap()
}

#[test]
fn globals_binding_failure_runs_no_after_hooks_but_finalizes() {
    let input = Invocation::default();
    let flags = generated_globals(&[], bind_fails);
    let hooks = Hooks::compose(|hooks| {
        hooks.register(generated_hook(
            (),
            read_sync_after,
            Some(record_sync_after as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
        hooks.register(generated_hook(
            (),
            read_sync_finally,
            Some(record_sync_finally as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
    })
    .unwrap();
    let mut context = generated_invocation_context("tool", &input, ExecutionMode::Sync);
    let error = invoke(SyncDispatch {
        context: &mut context,
        input: &input,
        globals: Some(&flags),
        services: None,
        hooks: Some(&hooks),
        sync_adapter: Some(ok_sync),
        mode_rejection: None,
        output_mode: crate::text_output::OutputMode::Text,
    })
    .0
    .unwrap_err();
    assert_eq!(error.message(), "bind failed");
    assert_eq!(context.phase(), LifecyclePhase::Finally);
    assert_eq!(take_calls(), ["sync_finally"]);
}

#[test]
fn globals_binding_failure_runs_no_after_hooks_but_finalizes_async() {
    // Async counterpart of the synchronous pin above (#312):
    // `invoke_async` binds globals before resolving or running the
    // handler, so the binding failure is primary, no before or
    // after hook and no handler runs, yet dispatch still advances
    // to `Finally` and runs the finally hooks.
    let input = Invocation::default();
    let flags = generated_globals(&[], bind_fails);
    let hooks = Hooks::compose(|hooks| {
        hooks.register(generated_hook(
            (),
            read_sync_before,
            Some(record_sync_before as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
        hooks.register(generated_hook(
            (),
            read_async_after,
            None,
            Some(record_async_after),
            ExecutionMode::Async,
        ));
        hooks.register(generated_hook(
            (),
            read_sync_finally,
            Some(record_sync_finally as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
    })
    .unwrap();
    let mut context = generated_invocation_context("tool", &input, ExecutionMode::Async);
    let (primary, secondary) = complete(invoke_async(AsyncDispatch {
        context: &mut context,
        input: &input,
        globals: Some(&flags),
        services: None,
        hooks: Some(&hooks),
        sync_adapter: None,
        async_adapter: Some(record_async_handler),
        output_mode: crate::text_output::OutputMode::Text,
    }));
    let error = primary.unwrap_err();
    assert_eq!(error.message(), "bind failed");
    assert!(secondary.is_empty());
    assert_eq!(context.phase(), LifecyclePhase::Finally);
    assert_eq!(take_calls(), ["sync_finally"]);
}

#[test]
fn globals_binding_failure_precedes_missing_sync_adapter() {
    // Synchronous dispatch binds globals before the mode check,
    // exactly like the asynchronous path (#215): the binding
    // failure stays primary even with no synchronous adapter.
    let input = Invocation::default();
    let flags = generated_globals(&[], bind_fails);
    let hooks = sync_finally_set();
    let mut context = generated_invocation_context("tool", &input, ExecutionMode::Sync);
    let error = invoke(SyncDispatch {
        context: &mut context,
        input: &input,
        globals: Some(&flags),
        services: None,
        hooks: Some(&hooks),
        sync_adapter: None,
        mode_rejection: None,
        output_mode: crate::text_output::OutputMode::Text,
    })
    .0
    .unwrap_err();
    assert_eq!(error.message(), "bind failed");
    assert_eq!(context.phase(), LifecyclePhase::Finally);
    assert_eq!(take_calls(), ["sync_finally"]);
}

#[test]
fn missing_sync_adapter_finalizes() {
    let input = Invocation::default();
    let hooks = sync_finally_set();
    let mut context = generated_invocation_context("tool", &input, ExecutionMode::Sync);
    let error = invoke(SyncDispatch {
        context: &mut context,
        input: &input,
        globals: None,
        services: None,
        hooks: Some(&hooks),
        sync_adapter: None,
        mode_rejection: None,
        output_mode: crate::text_output::OutputMode::Text,
    })
    .0
    .unwrap_err();
    assert!(
        error.message().contains("minimal sync executor"),
        "unexpected error: {}",
        error.message()
    );
    assert_eq!(context.phase(), LifecyclePhase::Finally);
    assert_eq!(take_calls(), ["sync_finally"]);
}

#[test]
fn finally_runners_collect_multiple_failures() {
    // Registration ok, failing, failing_2 runs in reverse: both
    // failures are collected in execution order and no finalizer is
    // skipped.
    let hooks = Hooks::compose(|hooks| {
        hooks.register(generated_hook(
            (),
            read_sync_finally,
            Some(record_sync_finally as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
        hooks.register(generated_hook(
            (),
            read_failing_sync_finally,
            Some(failing_sync_finally as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
        hooks.register(generated_hook(
            (),
            read_failing_sync_finally_2,
            Some(failing_sync_finally as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
    })
    .unwrap();
    let failures = run_secondary_hooks_sync(
        Some(&hooks),
        None,
        &CancellationToken::new(),
        HookKind::Finally,
        LifecyclePhase::Finally,
    );
    assert_eq!(failures.len(), 2);
    assert!(
        failures
            .iter()
            .all(|failure| failure.phase() == LifecyclePhase::Finally)
    );
    assert!(
        failures
            .iter()
            .all(|failure| failure.error().message() == "finally failed")
    );
    assert_eq!(
        take_calls(),
        [
            "failing_sync_finally",
            "failing_sync_finally",
            "sync_finally"
        ]
    );

    // The async runner awaits async finalizers and collects sync and
    // async failures alike, in reverse execution order.
    let hooks = Hooks::compose(|hooks| {
        hooks.register(generated_hook(
            (),
            read_failing_sync_finally,
            Some(failing_sync_finally as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
        hooks.register(generated_hook(
            (),
            read_failing_async_finally,
            None,
            Some(failing_async_finally),
            ExecutionMode::Async,
        ));
    })
    .unwrap();
    let failures = complete(run_secondary_hooks_async(
        Some(&hooks),
        None,
        &CancellationToken::new(),
        HookKind::Finally,
        LifecyclePhase::Finally,
    ));
    assert_eq!(failures.len(), 2);
    assert_eq!(failures[0].error().message(), "async finally failed");
    assert_eq!(failures[1].error().message(), "finally failed");
    assert_eq!(
        take_calls(),
        ["failing_async_finally", "failing_sync_finally"]
    );
}

#[test]
fn application_entry_points_finalize_after_globals_failure() {
    let commands = entry_commands();
    let flags = generated_globals(&[], bind_fails);
    let hooks = Hooks::compose(|hooks| {
        hooks.register(generated_hook(
            (),
            read_sync_finally,
            Some(record_sync_finally as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
        hooks.register(generated_hook(
            (),
            read_failing_sync_finally,
            Some(failing_sync_finally as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
        hooks.register(generated_hook(
            (),
            read_sync_finally_b,
            Some(record_sync_finally_b as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
    })
    .unwrap();
    let expected = ["sync_finally_b", "failing_sync_finally", "sync_finally"];

    // CommandApplication::run path: the binding failure stays primary
    // and every finally hook runs in reverse order.
    let error = TreeExec::application(
        "tool",
        &commands,
        Some(&flags),
        None,
        Some(&hooks),
        None,
        None,
    )
    .exec_sync(["tool", "entry-leaf"])
    .0
    .unwrap_err();
    assert_eq!(error.message(), "bind failed");
    assert_eq!(take_calls(), expected);

    // CommandApplication::run_async path: same boundary.
    let error = complete(
        TreeExec::application(
            "tool",
            &commands,
            Some(&flags),
            None,
            Some(&hooks),
            None,
            None,
        )
        .exec_async(["tool", "entry-leaf"]),
    )
    .0
    .unwrap_err();
    assert_eq!(error.message(), "bind failed");
    assert_eq!(take_calls(), expected);

    // CommandApplication::run_tokio path: same boundary.
    #[cfg(feature = "tokio")]
    {
        let error = TreeExec::application(
            "tool",
            &commands,
            Some(&flags),
            None,
            Some(&hooks),
            None,
            None,
        )
        .exec_tokio(
            crate::execution::TokioFlavor::CurrentThread,
            ["tool", "entry-leaf"],
        )
        .0
        .unwrap_err();
        assert_eq!(error.message(), "bind failed");
        assert_eq!(take_calls(), expected);
    }
}

fn read_sync_before(_: &()) -> HookMetadata<'static> {
    HookMetadata::new("probe_sync_before", HookKind::Before)
}

fn record_sync_before(
    _services: Option<&FrozenServices>,
    _token: CancellationToken,
) -> Result<(), CommandError> {
    record_call("before");
    Ok(())
}

fn cancelling_sync_before(
    _services: Option<&FrozenServices>,
    token: CancellationToken,
) -> Result<(), CommandError> {
    record_call("before");
    token.cancel();
    Ok(())
}

fn record_sync_handler(
    _input: &Invocation,
    _bound: Option<Box<dyn Any>>,
    _services: Option<&FrozenServices>,
    _token: CancellationToken,
    _output_mode: crate::text_output::OutputMode,
) -> Result<Box<dyn Any>, CommandError> {
    record_call("handler");
    Ok(Box::new("ok"))
}

type HandlerFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Box<dyn Any>, CommandError>> + Send + 'a>>;

fn cancelling_async_handler<'a>(
    _input: &'a Invocation,
    _bound: Option<Box<dyn Any>>,
    _services: Option<&'a FrozenServices>,
    token: CancellationToken,
    _output_mode: crate::text_output::OutputMode,
) -> HandlerFuture<'a> {
    Box::pin(async move {
        struct Guard;
        impl Drop for Guard {
            fn drop(&mut self) {
                record_call("guard_dropped");
            }
        }
        let _guard = Guard;
        token.cancelled().await;
        Err(CommandError::general("cancelled"))
    })
}

fn before_and_finally_set(before: SyncHookAdapter) -> HookSet {
    Hooks::compose(|hooks| {
        hooks.register(generated_hook(
            (),
            read_sync_before,
            Some(before),
            None,
            ExecutionMode::Sync,
        ));
        hooks.register(generated_hook(
            (),
            read_sync_finally,
            Some(record_sync_finally as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
    })
    .unwrap()
}

#[test]
fn pre_cancelled_invocation_skips_before_hooks_and_handler_but_finalizes() {
    let input = Invocation::default();
    let mut context = generated_invocation_context("tool", &input, ExecutionMode::Sync);
    context.cancellation_token().cancel();
    let hooks = before_and_finally_set(record_sync_before as SyncHookAdapter);

    let (primary, secondary) = invoke(SyncDispatch {
        context: &mut context,
        input: &input,
        globals: None,
        services: None,
        hooks: Some(&hooks),
        sync_adapter: Some(record_sync_handler),
        mode_rejection: None,
        output_mode: crate::text_output::OutputMode::Text,
    });

    let error = primary.unwrap_err();
    assert_eq!(error.message(), "invocation cancelled");
    assert!(secondary.is_empty());
    assert_eq!(take_calls(), ["sync_finally"]);
    assert_eq!(context.phase(), LifecyclePhase::Finally);
}

#[test]
fn before_hook_cancellation_skips_handler_but_finalizes() {
    let input = Invocation::default();
    let mut context = generated_invocation_context("tool", &input, ExecutionMode::Sync);
    let hooks = before_and_finally_set(cancelling_sync_before as SyncHookAdapter);

    let (primary, _secondary) = invoke(SyncDispatch {
        context: &mut context,
        input: &input,
        globals: None,
        services: None,
        hooks: Some(&hooks),
        sync_adapter: Some(record_sync_handler),
        mode_rejection: None,
        output_mode: crate::text_output::OutputMode::Text,
    });

    let error = primary.unwrap_err();
    assert_eq!(error.message(), "invocation cancelled");
    assert_eq!(take_calls(), ["before", "sync_finally"]);
    assert_eq!(context.phase(), LifecyclePhase::Finally);
}

#[test]
fn async_handler_wakes_on_cancellation_during_await_and_drops_its_guard() {
    let input = Invocation::default();
    let mut context = generated_invocation_context("tool", &input, ExecutionMode::Async);
    let source = context.cancellation_token();
    let hooks = before_and_finally_set(record_sync_before as SyncHookAdapter);
    let mut future = Box::pin(invoke_async(AsyncDispatch {
        context: &mut context,
        input: &input,
        globals: None,
        services: None,
        hooks: Some(&hooks),
        sync_adapter: None,
        async_adapter: Some(cancelling_async_handler),
        output_mode: crate::text_output::OutputMode::Text,
    }));

    let mut waker_context = Context::from_waker(Waker::noop());
    assert!(matches!(
        future.as_mut().poll(&mut waker_context),
        Poll::Pending
    ));
    assert_eq!(take_calls(), ["before"]);

    source.cancel();

    let (primary, secondary) = match future.as_mut().poll(&mut waker_context) {
        Poll::Ready(outcome) => outcome,
        Poll::Pending => panic!("handler future stayed pending after cancellation"),
    };
    drop(future);
    let error = primary.unwrap_err();
    assert_eq!(error.message(), "cancelled");
    assert!(secondary.is_empty());
    assert_eq!(take_calls(), ["guard_dropped", "sync_finally"]);
    assert_eq!(context.phase(), LifecyclePhase::Finally);
}

fn record_async_handler<'a>(
    _input: &'a Invocation,
    _bound: Option<Box<dyn Any>>,
    _services: Option<&'a FrozenServices>,
    _token: CancellationToken,
    _output_mode: crate::text_output::OutputMode,
) -> HandlerFuture<'a> {
    Box::pin(async move {
        record_call("handler");
        Ok::<Box<dyn Any>, CommandError>(Box::new("ok"))
    })
}

#[test]
fn pre_cancelled_async_invocation_skips_before_hooks_and_handler_but_finalizes() {
    let input = Invocation::default();
    let mut context = generated_invocation_context("tool", &input, ExecutionMode::Async);
    context.cancellation_token().cancel();
    let hooks = before_and_finally_set(record_sync_before as SyncHookAdapter);

    let (primary, secondary) = complete(invoke_async(AsyncDispatch {
        context: &mut context,
        input: &input,
        globals: None,
        services: None,
        hooks: Some(&hooks),
        sync_adapter: None,
        async_adapter: Some(record_async_handler),
        output_mode: crate::text_output::OutputMode::Text,
    }));

    let error = primary.unwrap_err();
    assert_eq!(error.message(), "invocation cancelled");
    assert!(secondary.is_empty());
    assert_eq!(take_calls(), ["sync_finally"]);
    assert_eq!(context.phase(), LifecyclePhase::Finally);
}

fn before_after_finally_set() -> HookSet {
    Hooks::compose(|hooks| {
        hooks.register(generated_hook(
            (),
            read_sync_before,
            Some(record_sync_before as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
        hooks.register(generated_hook(
            (),
            read_sync_after,
            Some(record_sync_after as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
        hooks.register(generated_hook(
            (),
            read_sync_finally,
            Some(record_sync_finally as SyncHookAdapter),
            None,
            ExecutionMode::Sync,
        ));
    })
    .unwrap()
}

#[test]
fn failed_handler_phase_transition_is_primary_and_still_finalizes_sync() {
    // A pre-advanced context makes the Before -> Handler advance fail:
    // dispatch must return the typed failure as the primary outcome
    // instead of panicking, skip the handler and the after hooks (no
    // handler outcome exists), still run the finally hooks, and report
    // the Finally phase (#305).
    let input = Invocation::default();
    let mut context = generated_invocation_context("tool", &input, ExecutionMode::Sync);
    assert!(context.set_phase(LifecyclePhase::After));
    let hooks = before_after_finally_set();

    let (primary, secondary) = invoke(SyncDispatch {
        context: &mut context,
        input: &input,
        globals: None,
        services: None,
        hooks: Some(&hooks),
        sync_adapter: Some(record_sync_handler),
        mode_rejection: None,
        output_mode: crate::text_output::OutputMode::Text,
    });

    let error = primary.unwrap_err();
    assert_eq!(
        error.message(),
        "failed to advance dispatch phase from After to Handler"
    );
    assert!(secondary.is_empty());
    assert_eq!(take_calls(), ["before", "sync_finally"]);
    assert_eq!(context.phase(), LifecyclePhase::Finally);
}

#[test]
fn failed_handler_phase_transition_is_primary_and_still_finalizes_async() {
    // Same forced transition failure on the asynchronous path (#305).
    let input = Invocation::default();
    let mut context = generated_invocation_context("tool", &input, ExecutionMode::Async);
    assert!(context.set_phase(LifecyclePhase::After));
    let hooks = before_after_finally_set();

    let (primary, secondary) = complete(invoke_async(AsyncDispatch {
        context: &mut context,
        input: &input,
        globals: None,
        services: None,
        hooks: Some(&hooks),
        sync_adapter: None,
        async_adapter: Some(record_async_handler),
        output_mode: crate::text_output::OutputMode::Text,
    }));

    let error = primary.unwrap_err();
    assert_eq!(
        error.message(),
        "failed to advance dispatch phase from After to Handler"
    );
    assert!(secondary.is_empty());
    assert_eq!(take_calls(), ["before", "sync_finally"]);
    assert_eq!(context.phase(), LifecyclePhase::Finally);
}
