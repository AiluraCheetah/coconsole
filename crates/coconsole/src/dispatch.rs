//! Leaf invocation dispatch shared by the root and nested executors.
//!
//! The dispatcher owns the invocation context phase: before hooks run in
//! registration order, the phase advances to `Handler` only after every
//! before hook succeeds, and to `After` once the handler outcome exists.
//! Hook adapters receive the frozen service registry only; the context
//! itself is never passed to them.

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
    // The handler outcome now exists, which is the `After` boundary;
    // after/finally hook dispatch joins this same context in #207-#208.
    assert!(
        context.set_phase(LifecyclePhase::After),
        "dispatcher must advance Handler -> After once the handler outcome exists"
    );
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
    // exists for both adapter kinds once either returns.
    assert!(
        context.set_phase(LifecyclePhase::After),
        "dispatcher must advance Handler -> After once the handler outcome exists"
    );
    returned.map(SyncOutcome::Returned)
}
