//! Leaf invocation dispatch shared by the root and nested executors.
//!
//! The dispatcher owns the invocation context phase: before hooks run in
//! registration order, the phase advances to `Handler` only after every
//! before hook succeeds, and to `After` once the handler outcome exists.
//! After hooks then run in reverse registration order at the `After`
//! boundary, observing the invocation without replacing the primary
//! outcome. Finally hooks close every initiated invocation: once dispatch
//! is entered for a selected handler, they run in reverse registration
//! order at the `Finally` boundary on success and on every failure path.
//! Hook adapters receive the frozen service registry only; the context
//! itself is never passed to them.

use coconsole_container::FrozenServices;
use coconsole_core::{
    error::CommandError,
    lifecycle::{ExecutionContext, HookKind, LifecyclePhase, SecondaryFailure},
};

use crate::{
    HookSet,
    execution::{AsyncAdapter, GlobalFlags, SyncAdapter, SyncOutcome},
    parser::Invocation,
};

/// Inputs for invoking the selected leaf on either execution path.
///
/// Grouping the context, invocation, bound-input source, frozen registry,
/// validated hook set, and generated adapters into named fields keeps each
/// dispatch call site readable as lifecycle consumers join them. The context
/// is the only mutable input, and only the dispatcher advances its phase.
pub(crate) struct Dispatch<'a> {
    pub(crate) context: &'a mut ExecutionContext,
    pub(crate) input: &'a Invocation,
    pub(crate) globals: Option<&'a GlobalFlags>,
    pub(crate) services: Option<&'a FrozenServices>,
    pub(crate) hooks: Option<&'a HookSet>,
    pub(crate) sync_adapter: Option<SyncAdapter>,
    pub(crate) async_adapter: Option<AsyncAdapter>,
}

/// Run registered before hooks in registration order on the synchronous
/// path, resolving their parameters from the frozen registry.
///
/// The first failure stops dispatch: later hooks never run and the caller
/// never invokes the handler. An asynchronous before hook cannot run here —
/// the synchronous path owns no executor and polling it would silently
/// switch modes — so it is rejected by name without being polled, exactly
/// like an asynchronous handler on this path.
fn run_before_hooks_sync(
    hooks: Option<&HookSet>,
    services: Option<&FrozenServices>,
) -> Result<(), CommandError> {
    let Some(hooks) = hooks else {
        return Ok(());
    };
    for entry in hooks.for_kind(HookKind::Before) {
        if let Some(adapter) = entry.sync_adapter() {
            adapter(services)?;
        } else if entry.async_adapter().is_some() {
            return Err(CommandError::general(format!(
                "asynchronous before hook '{}' cannot run on the synchronous execution \
                 path; use the asynchronous entry point (run_async) instead",
                entry.declared_name()
            )));
        } else {
            return Err(CommandError::general(format!(
                "before hook '{}' has no synchronous adapter",
                entry.declared_name()
            )));
        }
    }
    Ok(())
}

/// Run registered before hooks in registration order on the asynchronous
/// path: synchronous hooks run inline on the polling thread, asynchronous
/// hooks are awaited through the caller's executor. The first failure stops
/// dispatch exactly as on the synchronous path.
async fn run_before_hooks_async(
    hooks: Option<&HookSet>,
    services: Option<&FrozenServices>,
) -> Result<(), CommandError> {
    let Some(hooks) = hooks else {
        return Ok(());
    };
    for entry in hooks.for_kind(HookKind::Before) {
        if let Some(adapter) = entry.sync_adapter() {
            adapter(services)?;
        } else if let Some(adapter) = entry.async_adapter() {
            adapter(services).await?;
        } else {
            return Err(CommandError::general(format!(
                "before hook '{}' has no adapter for the asynchronous execution path",
                entry.declared_name()
            )));
        }
    }
    Ok(())
}

/// Run registered after hooks in reverse registration order on the
/// synchronous path, resolving their parameters from the frozen registry.
///
/// After hooks observe the handler outcome; they never replace it. A
/// failing after hook therefore neither changes the primary outcome nor
/// skips the remaining after hooks: its failure is collected and returned
/// as a secondary failure (#209), in execution order. An asynchronous
/// after hook cannot run here — the synchronous path owns no executor and
/// polling it would silently switch modes, while rejecting it would
/// replace the primary outcome — so it is skipped without being polled
/// (it does not run, so it reports no failure) and the remaining
/// synchronous after hooks still run.
fn run_after_hooks_sync(
    hooks: Option<&HookSet>,
    services: Option<&FrozenServices>,
) -> Vec<SecondaryFailure> {
    let mut failures = Vec::new();
    let Some(hooks) = hooks else {
        return failures;
    };
    for entry in hooks
        .entries()
        .iter()
        .rev()
        .filter(|entry| entry.kind() == HookKind::After)
    {
        if let Some(adapter) = entry.sync_adapter()
            && let Err(error) = adapter(services)
        {
            failures.push(SecondaryFailure::new(LifecyclePhase::After, error));
        }
    }
    failures
}

/// Run registered after hooks in reverse registration order on the
/// asynchronous path: synchronous hooks run inline on the polling thread,
/// asynchronous hooks are awaited through the caller's executor. The
/// observation contract matches the synchronous path exactly — every
/// after hook runs, and no after-hook failure replaces the primary
/// outcome: failures are collected in execution order as secondary
/// failures (#209).
async fn run_after_hooks_async(
    hooks: Option<&HookSet>,
    services: Option<&FrozenServices>,
) -> Vec<SecondaryFailure> {
    let mut failures = Vec::new();
    let Some(hooks) = hooks else {
        return failures;
    };
    for entry in hooks
        .entries()
        .iter()
        .rev()
        .filter(|entry| entry.kind() == HookKind::After)
    {
        let outcome = if let Some(adapter) = entry.sync_adapter() {
            adapter(services)
        } else if let Some(adapter) = entry.async_adapter() {
            adapter(services).await
        } else {
            continue;
        };
        if let Err(error) = outcome {
            failures.push(SecondaryFailure::new(LifecyclePhase::After, error));
        }
    }
    failures
}

/// Run registered finally hooks in reverse registration order on the
/// synchronous path, resolving their parameters from the frozen registry.
///
/// Finally hooks close every initiated invocation, so this runner is the
/// last step of the synchronous invoke path: it runs after the primary
/// outcome is known, on success and on every failure path alike. A failing finalizer
/// never replaces the primary outcome and never skips the remaining
/// finalizers; its failure is collected and returned so the caller can
/// surface it as a secondary failure (#209).
/// An asynchronous finally hook cannot run here — the synchronous path
/// owns no executor and polling it would silently switch modes — so it is
/// skipped without being polled and the remaining synchronous finalizers
/// still run.
fn run_finally_hooks_sync(
    hooks: Option<&HookSet>,
    services: Option<&FrozenServices>,
) -> Vec<SecondaryFailure> {
    let mut failures = Vec::new();
    let Some(hooks) = hooks else {
        return failures;
    };
    for entry in hooks
        .entries()
        .iter()
        .rev()
        .filter(|entry| entry.kind() == HookKind::Finally)
    {
        if let Some(adapter) = entry.sync_adapter()
            && let Err(error) = adapter(services)
        {
            failures.push(SecondaryFailure::new(LifecyclePhase::Finally, error));
        }
    }
    failures
}

/// Run registered finally hooks in reverse registration order on the
/// asynchronous path: synchronous hooks run inline on the polling thread,
/// asynchronous hooks are awaited through the caller's executor. The
/// finalization contract matches the synchronous path exactly — every
/// finally hook runs on every initiated path, failures are collected in
/// execution order for #209, and no finalizer failure replaces the
/// primary outcome.
async fn run_finally_hooks_async(
    hooks: Option<&HookSet>,
    services: Option<&FrozenServices>,
) -> Vec<SecondaryFailure> {
    let mut failures = Vec::new();
    let Some(hooks) = hooks else {
        return failures;
    };
    for entry in hooks
        .entries()
        .iter()
        .rev()
        .filter(|entry| entry.kind() == HookKind::Finally)
    {
        let outcome = if let Some(adapter) = entry.sync_adapter() {
            adapter(services)
        } else if let Some(adapter) = entry.async_adapter() {
            adapter(services).await
        } else {
            continue;
        };
        if let Err(error) = outcome {
            failures.push(SecondaryFailure::new(LifecyclePhase::Finally, error));
        }
    }
    failures
}

/// Invoke the selected leaf on the synchronous path.
///
/// Returns the primary outcome — handler success, a boxed handler
/// failure, or the first failure that stopped dispatch (binding, before
/// hook, adapter) verbatim — alongside every secondary failure in
/// deterministic execution order: after-hook failures first (reverse
/// registration order), then finally-hook failures (reverse registration
/// order). Secondaries never replace the primary outcome (#209).
pub(crate) fn invoke(
    dispatch: Dispatch<'_>,
) -> (Result<SyncOutcome, CommandError>, Vec<SecondaryFailure>) {
    let Dispatch {
        context,
        input,
        globals,
        services,
        hooks,
        sync_adapter,
        ..
    } = dispatch;
    // The primary outcome covers every exit from dispatch entry, including
    // the early failures before the handler can run; finally hooks below
    // close all of them. After hooks run only where a handler outcome
    // exists, inside this computation, and their failures are captured
    // here in execution order.
    let mut after_failures = Vec::new();
    let primary = (|| {
        let adapter = sync_adapter.ok_or_else(|| {
            CommandError::general(
                "command requires an execution path beyond the minimal sync executor",
            )
        })?;
        let bound = globals.map(|group| (group.bind)(input)).transpose()?;
        // Before hooks run after parsing and global binding, before the
        // handler; any failure is the primary failure and the handler
        // never runs.
        run_before_hooks_sync(hooks, services)?;
        assert!(
            context.set_phase(LifecyclePhase::Handler),
            "dispatcher must advance Before -> Handler once every before hook succeeded"
        );
        let returned = adapter(input, bound, services);
        // The handler outcome now exists, which is the `After` boundary:
        // after hooks observe it in reverse registration order here. The
        // primary outcome is returned verbatim below; after failures are
        // secondary and never replace it.
        assert!(
            context.set_phase(LifecyclePhase::After),
            "dispatcher must advance Handler -> After once the handler outcome exists"
        );
        after_failures = run_after_hooks_sync(hooks, services);
        returned.map(SyncOutcome::Returned)
    })();
    assert!(
        context.set_phase(LifecyclePhase::Finally),
        "dispatcher must advance to Finally once the primary outcome is known"
    );
    // Deterministic secondary order: after failures (execution order),
    // then finally failures (execution order). Neither replaces the
    // primary outcome computed above.
    let mut secondary = after_failures;
    secondary.extend(run_finally_hooks_sync(hooks, services));
    (primary, secondary)
}

/// Invoke the selected leaf on the asynchronous path.
///
/// An async adapter is polled (through the caller's executor, never here);
/// a sync-only leaf runs inline. A leaf with neither adapter is rejected
/// rather than silently switching modes.
pub(crate) async fn invoke_async(
    dispatch: Dispatch<'_>,
) -> (Result<SyncOutcome, CommandError>, Vec<SecondaryFailure>) {
    let Dispatch {
        context,
        input,
        globals,
        services,
        hooks,
        sync_adapter,
        async_adapter,
    } = dispatch;
    // Same structure as the synchronous path: the primary outcome covers
    // every exit from dispatch entry, after hooks run only where a handler
    // outcome exists inside this computation (capturing their failures in
    // execution order), and finally hooks below close every path. The
    // returned pair is (primary, secondaries after-then-finally).
    let (primary, mut secondary) = async {
        let bound = match globals.map(|group| (group.bind)(input)).transpose() {
            Ok(bound) => bound,
            Err(error) => return (Err(error), Vec::new()),
        };
        if async_adapter.is_none() && sync_adapter.is_none() {
            return (
                Err(CommandError::general(
                    "command requires an execution path beyond the minimal async executor",
                )),
                Vec::new(),
            );
        }
        // Same before-hook boundary as the synchronous path: registration
        // order, first failure is primary and prevents the handler.
        if let Err(error) = run_before_hooks_async(hooks, services).await {
            return (Err(error), Vec::new());
        }
        assert!(
            context.set_phase(LifecyclePhase::Handler),
            "dispatcher must advance Before -> Handler once every before hook succeeded"
        );
        let returned = if let Some(adapter) = async_adapter {
            adapter(input, bound, services).await
        } else if let Some(adapter) = sync_adapter {
            adapter(input, bound, services)
        } else {
            return (
                Err(CommandError::general(
                    "command requires an execution path beyond the minimal async executor",
                )),
                Vec::new(),
            );
        };
        // Same `After` boundary as the synchronous path: the handler
        // outcome exists for both adapter kinds once either returns, so
        // after hooks observe it in reverse registration order here too.
        // Their failures are secondary and never replace the primary.
        assert!(
            context.set_phase(LifecyclePhase::After),
            "dispatcher must advance Handler -> After once the handler outcome exists"
        );
        let after_failures = run_after_hooks_async(hooks, services).await;
        (returned.map(SyncOutcome::Returned), after_failures)
    }
    .await;
    assert!(
        context.set_phase(LifecyclePhase::Finally),
        "dispatcher must advance to Finally once the primary outcome is known"
    );
    secondary.extend(run_finally_hooks_async(hooks, services).await);
    (primary, secondary)
}

#[cfg(test)]
mod tests {
    //! Entry-point and no-outcome boundaries for after-hook dispatch:
    //! the `CommandApplication` executors dispatch after hooks exactly
    //! like the root/nested executors, and a globals-binding failure
    //! produces no handler outcome, so no after hooks run there — but the
    //! initiated lifecycle still finalizes (#208). The finally runners
    //! also collect every finalizer failure for the reporting contract.

    use std::any::Any;
    use std::cell::RefCell;
    use std::future::Future;
    use std::pin::Pin;
    use std::task::{Context, Poll, Waker};

    use coconsole_core::command::ExecutionMode;
    use coconsole_core::lifecycle::{HookMetadata, LifecyclePhase};
    use coconsole_core::metadata::{CommandIdentity, CommandMetadata, CommandName, SchemaVersion};

    use super::*;
    use crate::Commands;
    use crate::commands::generated_command;
    use crate::execution::{
        execute_application_async_full, execute_application_full, generated_globals,
        generated_invocation_context,
    };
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
    ) -> Result<Box<dyn Any>, CommandError> {
        Ok(Box::new("ok"))
    }

    fn bind_fails(_input: &Invocation) -> Result<Box<dyn Any>, CommandError> {
        Err(CommandError::general("bind failed"))
    }

    fn record_sync_after(_services: Option<&FrozenServices>) -> Result<(), CommandError> {
        record_call("sync_after");
        Ok(())
    }

    fn record_async_after<'a>(
        _services: Option<&'a FrozenServices>,
    ) -> Pin<Box<dyn Future<Output = Result<(), CommandError>> + Send + 'a>> {
        Box::pin(async {
            record_call("async_after");
            Ok(())
        })
    }

    fn record_sync_finally(_services: Option<&FrozenServices>) -> Result<(), CommandError> {
        record_call("sync_finally");
        Ok(())
    }

    fn failing_sync_finally(_services: Option<&FrozenServices>) -> Result<(), CommandError> {
        record_call("failing_sync_finally");
        Err(CommandError::general("finally failed"))
    }

    fn failing_async_finally<'a>(
        _services: Option<&'a FrozenServices>,
    ) -> Pin<Box<dyn Future<Output = Result<(), CommandError>> + Send + 'a>> {
        Box::pin(async {
            record_call("failing_async_finally");
            Err(CommandError::general("async finally failed"))
        })
    }

    fn record_sync_finally_b(_services: Option<&FrozenServices>) -> Result<(), CommandError> {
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

    fn complete<F: Future>(future: F) -> F::Output {
        let mut future = Box::pin(future);
        for _ in 0..100 {
            if let Poll::Ready(output) = future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
            {
                return output;
            }
        }
        panic!("future did not complete within bounded polls");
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

        // The CommandApplication::run path (execute_application_full)
        // dispatches the registered after hook once the handler outcome
        // exists.
        let outcome = execute_application_full(
            "tool",
            &commands,
            None,
            None,
            Some(&sync_after_set()),
            None,
            ["tool", "entry-leaf"],
        )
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
        let outcome = complete(execute_application_async_full(
            "tool",
            &commands,
            None,
            None,
            Some(&hooks),
            None,
            ["tool", "entry-leaf"],
        ))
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
        let error = invoke(Dispatch {
            context: &mut context,
            input: &input,
            globals: Some(&flags),
            services: None,
            hooks: Some(&hooks),
            sync_adapter: Some(ok_sync),
            async_adapter: None,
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
        let error = invoke(Dispatch {
            context: &mut context,
            input: &input,
            globals: None,
            services: None,
            hooks: Some(&hooks),
            sync_adapter: None,
            async_adapter: None,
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
        let failures = run_finally_hooks_sync(Some(&hooks), None);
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
        let failures = complete(run_finally_hooks_async(Some(&hooks), None));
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
        let error = execute_application_full(
            "tool",
            &commands,
            Some(&flags),
            None,
            Some(&hooks),
            None,
            ["tool", "entry-leaf"],
        )
        .0
        .unwrap_err();
        assert_eq!(error.message(), "bind failed");
        assert_eq!(take_calls(), expected);

        // CommandApplication::run_async path: same boundary.
        let error = complete(execute_application_async_full(
            "tool",
            &commands,
            Some(&flags),
            None,
            Some(&hooks),
            None,
            ["tool", "entry-leaf"],
        ))
        .0
        .unwrap_err();
        assert_eq!(error.message(), "bind failed");
        assert_eq!(take_calls(), expected);

        // CommandApplication::run_tokio path: same boundary.
        #[cfg(feature = "tokio")]
        {
            let error = crate::execution::execute_application_tokio_full(
                "tool",
                &commands,
                Some(&flags),
                None,
                Some(&hooks),
                None,
                crate::execution::TokioFlavor::CurrentThread,
                ["tool", "entry-leaf"],
            )
            .0
            .unwrap_err();
            assert_eq!(error.message(), "bind failed");
            assert_eq!(take_calls(), expected);
        }
    }
}
