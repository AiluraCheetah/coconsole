//! Leaf invocation dispatch shared by the root and nested executors.
//!
//! The dispatcher owns the invocation context phase: before hooks run in
//! registration order, the phase advances to `Handler` only after every
//! before hook succeeds, and to `After` once the handler outcome exists.
//! After hooks then run in reverse registration order at the `After`
//! boundary, observing the invocation without replacing the primary
//! outcome. Hook adapters receive the frozen service registry only; the
//! context itself is never passed to them.

use coconsole_container::FrozenServices;
use coconsole_core::{
    error::CommandError,
    lifecycle::{ExecutionContext, HookKind, LifecyclePhase},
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
/// skips the remaining after hooks: its failure is dropped here and
/// retained as a secondary failure by #209. An asynchronous after hook
/// cannot run here — the synchronous path owns no executor and polling it
/// would silently switch modes, while rejecting it would replace the
/// primary outcome — so it is skipped without being polled and the
/// remaining synchronous after hooks still run.
fn run_after_hooks_sync(hooks: Option<&HookSet>, services: Option<&FrozenServices>) {
    let Some(hooks) = hooks else {
        return;
    };
    for entry in hooks
        .entries()
        .iter()
        .rev()
        .filter(|entry| entry.kind() == HookKind::After)
    {
        if let Some(adapter) = entry.sync_adapter() {
            let _ = adapter(services);
        }
    }
}

/// Run registered after hooks in reverse registration order on the
/// asynchronous path: synchronous hooks run inline on the polling thread,
/// asynchronous hooks are awaited through the caller's executor. The
/// observation contract matches the synchronous path exactly — every
/// after hook runs, and no after-hook failure replaces the primary
/// outcome (secondary retention is #209).
async fn run_after_hooks_async(hooks: Option<&HookSet>, services: Option<&FrozenServices>) {
    let Some(hooks) = hooks else {
        return;
    };
    for entry in hooks
        .entries()
        .iter()
        .rev()
        .filter(|entry| entry.kind() == HookKind::After)
    {
        if let Some(adapter) = entry.sync_adapter() {
            let _ = adapter(services);
        } else if let Some(adapter) = entry.async_adapter() {
            let _ = adapter(services).await;
        }
    }
}

pub(crate) fn invoke(dispatch: Dispatch<'_>) -> Result<SyncOutcome, CommandError> {
    let Dispatch {
        context,
        input,
        globals,
        services,
        hooks,
        sync_adapter,
        ..
    } = dispatch;
    let adapter = sync_adapter.ok_or_else(|| {
        CommandError::general("command requires an execution path beyond the minimal sync executor")
    })?;
    let bound = globals.map(|group| (group.bind)(input)).transpose()?;
    // Before hooks run after parsing and global binding, before the handler;
    // any failure is the primary failure and the handler never runs.
    run_before_hooks_sync(hooks, services)?;
    assert!(
        context.set_phase(LifecyclePhase::Handler),
        "dispatcher must advance Before -> Handler once every before hook succeeded"
    );
    let returned = adapter(input, bound, services);
    // The handler outcome now exists, which is the `After` boundary:
    // after hooks observe it in reverse registration order here, while
    // finally dispatch (#208) joins this same context later. The primary
    // outcome is returned verbatim below.
    assert!(
        context.set_phase(LifecyclePhase::After),
        "dispatcher must advance Handler -> After once the handler outcome exists"
    );
    run_after_hooks_sync(hooks, services);
    returned.map(SyncOutcome::Returned)
}

/// Invoke the selected leaf on the asynchronous path.
///
/// An async adapter is polled (through the caller's executor, never here);
/// a sync-only leaf runs inline. A leaf with neither adapter is rejected
/// rather than silently switching modes.
pub(crate) async fn invoke_async(dispatch: Dispatch<'_>) -> Result<SyncOutcome, CommandError> {
    let Dispatch {
        context,
        input,
        globals,
        services,
        hooks,
        sync_adapter,
        async_adapter,
    } = dispatch;
    let bound = globals.map(|group| (group.bind)(input)).transpose()?;
    if async_adapter.is_none() && sync_adapter.is_none() {
        return Err(CommandError::general(
            "command requires an execution path beyond the minimal async executor",
        ));
    }
    // Same before-hook boundary as the synchronous path: registration order,
    // first failure is primary and prevents the handler.
    run_before_hooks_async(hooks, services).await?;
    assert!(
        context.set_phase(LifecyclePhase::Handler),
        "dispatcher must advance Before -> Handler once every before hook succeeded"
    );
    let returned = if let Some(adapter) = async_adapter {
        adapter(input, bound, services).await
    } else if let Some(adapter) = sync_adapter {
        adapter(input, bound, services)
    } else {
        return Err(CommandError::general(
            "command requires an execution path beyond the minimal async executor",
        ));
    };
    // Same `After` boundary as the synchronous path: the handler outcome
    // exists for both adapter kinds once either returns, so after hooks
    // observe it in reverse registration order here too. The primary
    // outcome is returned verbatim below.
    assert!(
        context.set_phase(LifecyclePhase::After),
        "dispatcher must advance Handler -> After once the handler outcome exists"
    );
    run_after_hooks_async(hooks, services).await;
    returned.map(SyncOutcome::Returned)
}

#[cfg(test)]
mod tests {
    //! Entry-point and no-outcome boundaries for after-hook dispatch:
    //! the `CommandApplication` executors dispatch after hooks exactly
    //! like the root/nested executors, and a globals-binding failure
    //! produces no handler outcome, so no after hooks run there.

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
        execute_application, execute_application_async, generated_globals,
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

        // The CommandApplication::run path (execute_application) dispatches
        // the registered after hook once the handler outcome exists.
        let outcome = execute_application(
            "tool",
            &commands,
            None,
            None,
            Some(&sync_after_set()),
            None,
            ["tool", "entry-leaf"],
        )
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
        let outcome = complete(execute_application_async(
            "tool",
            &commands,
            None,
            None,
            Some(&hooks),
            None,
            ["tool", "entry-leaf"],
        ))
        .unwrap();
        assert!(matches!(outcome, SyncOutcome::Returned(_)));
        assert_eq!(take_calls(), ["async_after", "sync_after"]);
    }

    #[test]
    fn globals_binding_failure_runs_no_after_hooks() {
        let input = Invocation::default();
        let flags = generated_globals(&[], bind_fails);
        let hooks = sync_after_set();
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
        .unwrap_err();
        assert_eq!(error.message(), "bind failed");
        assert_eq!(context.phase(), LifecyclePhase::Before);
        assert_eq!(take_calls(), Vec::<&'static str>::new());
    }
}
