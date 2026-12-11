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
//! A failed phase advance before the handler runs is the primary
//! failure; a failed advance once the handler outcome exists is a
//! secondary failure in execution order and never replaces that outcome.
//! Finally hooks still run on both paths.
//! Hook adapters receive the frozen service registry and a clone of the
//! invocation's cancellation token; the context itself is never passed to
//! them. Dispatch observes cancellation cooperatively at entry and again
//! before the handler: an already-cancelled invocation runs no before
//! hooks or handler, still finalizes, and fails with
//! `invocation cancelled`. Work that observes cancellation while running
//! returns its own error; nothing is forcibly interrupted.

use coconsole_container::FrozenServices;
use coconsole_core::{
    error::CommandError,
    lifecycle::{CancellationToken, ExecutionContext, HookKind, LifecyclePhase, SecondaryFailure},
};

use crate::{
    HookSet,
    execution::{AsyncAdapter, GlobalFlags, SyncAdapter, SyncOutcome},
    parser::Invocation,
    text_output::OutputMode,
};

/// Inputs for invoking the selected leaf on the synchronous path.
///
/// Each execution path receives only the inputs it uses: the sync
/// inputs carry no async adapter, so supplying one to this path is
/// impossible by construction instead of being silently dropped. Grouping
/// the context, invocation, bound-input source, frozen registry, validated
/// hook set, and generated adapter into named fields keeps each dispatch
/// call site readable as lifecycle consumers join them. The context is the
/// only mutable input, and only the dispatcher advances its phase.
pub(crate) struct SyncDispatch<'a> {
    pub(crate) context: &'a mut ExecutionContext,
    pub(crate) input: &'a Invocation,
    pub(crate) globals: Option<&'a GlobalFlags>,
    pub(crate) services: Option<&'a FrozenServices>,
    pub(crate) hooks: Option<&'a HookSet>,
    pub(crate) sync_adapter: Option<SyncAdapter>,
    /// Precomputed named rejection used when the
    /// sync path has no adapter for the selected leaf (application tree
    /// path only; `None` keeps the generic dispatch message).
    pub(crate) mode_rejection: Option<String>,
    /// Resolved output mode for this invocation (SPEC-16): computed by
    /// the executor from command/per-call/global layers before
    /// dispatch, never mutated here. The adapter guard and the
    /// feature-off rejection read it; rendering receives the same
    /// resolved value back from the executor.
    pub(crate) output_mode: OutputMode,
}

/// Inputs for invoking the selected leaf on the asynchronous path.
///
/// The async path may run either adapter kind — an async adapter is polled
/// through the caller's executor and a sync-only leaf runs inline — so both
/// adapters belong here. It carries no `mode_rejection`: that named sync
/// rejection is never consulted on this path, so it cannot be supplied —
/// and silently dropped — here.
pub(crate) struct AsyncDispatch<'a> {
    pub(crate) context: &'a mut ExecutionContext,
    pub(crate) input: &'a Invocation,
    pub(crate) globals: Option<&'a GlobalFlags>,
    pub(crate) services: Option<&'a FrozenServices>,
    pub(crate) hooks: Option<&'a HookSet>,
    pub(crate) sync_adapter: Option<SyncAdapter>,
    pub(crate) async_adapter: Option<AsyncAdapter>,
    /// Resolved output mode for this invocation (see
    /// [`SyncDispatch::output_mode`]).
    pub(crate) output_mode: OutputMode,
}

/// Feature-off rejection for a resolved machine mode (SPEC-16): with
/// the `json` feature absent, machine mode is unavailable, so a
/// per-call `Machine` selection fails before before-hooks and the
/// handler (finally hooks still finalize, as for a globals-binding
/// failure), exit 1 with a text diagnostic. The command layer is
/// evaluated before this gate during resolution, so a
/// `machine = false` leaf resolves text and never lands here.
fn machine_feature_rejection(mode: OutputMode) -> Option<CommandError> {
    if mode.is_machine() && !cfg!(feature = "json") {
        Some(CommandError::general(
            "machine output mode requires the 'json' feature, which is not enabled in this build",
        ))
    } else {
        None
    }
}

/// Advances the invocation context to `target`, as a typed failure.
///
/// `set_phase` returns `false` and leaves the phase unchanged when the
/// advance would move backwards, so reading the phase after a failure
/// still names the phase dispatch was stuck at. Callers decide the
/// failure's precedence by where the advance sits: before the handler
/// outcome exists it is primary, and once that outcome exists it is
/// secondary and never replaces it.
fn advance_phase(
    context: &mut ExecutionContext,
    target: LifecyclePhase,
) -> Result<(), CommandError> {
    // Secondary-failure precedence (#305, #209).
    if context.set_phase(target) {
        Ok(())
    } else {
        Err(CommandError::general(format!(
            "failed to advance dispatch phase from {:?} to {target:?}",
            context.phase()
        )))
    }
}

/// Runs registered before hooks in registration order on the synchronous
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
    cancellation: &CancellationToken,
) -> Result<(), CommandError> {
    let Some(hooks) = hooks else {
        return Ok(());
    };
    for entry in hooks.for_kind(HookKind::Before) {
        if let Some(adapter) = entry.sync_adapter() {
            adapter(services, cancellation.clone())?;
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

/// Runs registered before hooks in registration order on the asynchronous
/// path: synchronous hooks run inline on the polling thread, asynchronous
/// hooks are awaited through the caller's executor. The first failure stops
/// dispatch exactly as on the synchronous path.
async fn run_before_hooks_async(
    hooks: Option<&HookSet>,
    services: Option<&FrozenServices>,
    cancellation: &CancellationToken,
) -> Result<(), CommandError> {
    let Some(hooks) = hooks else {
        return Ok(());
    };
    for entry in hooks.for_kind(HookKind::Before) {
        if let Some(adapter) = entry.sync_adapter() {
            adapter(services, cancellation.clone())?;
        } else if let Some(adapter) = entry.async_adapter() {
            adapter(services, cancellation.clone()).await?;
        } else {
            return Err(CommandError::general(format!(
                "before hook '{}' has no adapter for the asynchronous execution path",
                entry.declared_name()
            )));
        }
    }
    Ok(())
}

/// Runs registered after hooks in reverse registration order on the
/// synchronous path, resolving their parameters from the frozen registry.
///
/// After hooks observe the handler outcome; they never replace it. A
/// failing after hook therefore neither changes the primary outcome nor
/// skips the remaining after hooks: its failure is collected and returned
/// as a secondary failure, in execution order. An asynchronous
/// after hook cannot run here — the synchronous path owns no executor and
/// polling it would silently switch modes, while rejecting it would
/// replace the primary outcome — so it is skipped without being polled
/// (it does not run, so it reports no failure) and the remaining
/// synchronous after hooks still run.
fn run_after_hooks_sync(
    hooks: Option<&HookSet>,
    services: Option<&FrozenServices>,
    cancellation: &CancellationToken,
) -> Vec<SecondaryFailure> {
    // Secondary failures (#209).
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
            && let Err(error) = adapter(services, cancellation.clone())
        {
            failures.push(SecondaryFailure::new(LifecyclePhase::After, error));
        }
    }
    failures
}

/// Runs registered after hooks in reverse registration order on the
/// asynchronous path: synchronous hooks run inline on the polling thread,
/// asynchronous hooks are awaited through the caller's executor. The
/// observation contract matches the synchronous path exactly — every
/// after hook runs, and no after-hook failure replaces the primary
/// outcome: failures are collected in execution order as secondary
/// failures.
async fn run_after_hooks_async(
    hooks: Option<&HookSet>,
    services: Option<&FrozenServices>,
    cancellation: &CancellationToken,
) -> Vec<SecondaryFailure> {
    // Secondary failures (#209).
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
            adapter(services, cancellation.clone())
        } else if let Some(adapter) = entry.async_adapter() {
            adapter(services, cancellation.clone()).await
        } else {
            continue;
        };
        if let Err(error) = outcome {
            failures.push(SecondaryFailure::new(LifecyclePhase::After, error));
        }
    }
    failures
}

/// Runs registered finally hooks in reverse registration order on the
/// synchronous path, resolving their parameters from the frozen registry.
///
/// Finally hooks close every initiated invocation, so this runner is the
/// last step of the synchronous invoke path: it runs after the primary
/// outcome is known, on success and on every failure path alike. A failing finalizer
/// never replaces the primary outcome and never skips the remaining
/// finalizers; its failure is collected and returned so the caller can
/// surface it as a secondary failure.
/// An asynchronous finally hook cannot run here — the synchronous path
/// owns no executor and polling it would silently switch modes — so it is
/// skipped without being polled and the remaining synchronous finalizers
/// still run.
fn run_finally_hooks_sync(
    hooks: Option<&HookSet>,
    services: Option<&FrozenServices>,
    cancellation: &CancellationToken,
) -> Vec<SecondaryFailure> {
    // Secondary failures (#209).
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
            && let Err(error) = adapter(services, cancellation.clone())
        {
            failures.push(SecondaryFailure::new(LifecyclePhase::Finally, error));
        }
    }
    failures
}

/// Runs registered finally hooks in reverse registration order on the
/// asynchronous path: synchronous hooks run inline on the polling thread,
/// asynchronous hooks are awaited through the caller's executor. The
/// finalization contract matches the synchronous path exactly — every
/// finally hook runs on every initiated path, failures are collected in
/// execution order as secondary failures, and no finalizer failure replaces
/// the primary outcome.
async fn run_finally_hooks_async(
    hooks: Option<&HookSet>,
    services: Option<&FrozenServices>,
    cancellation: &CancellationToken,
) -> Vec<SecondaryFailure> {
    // Secondary failures (#209).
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
            adapter(services, cancellation.clone())
        } else if let Some(adapter) = entry.async_adapter() {
            adapter(services, cancellation.clone()).await
        } else {
            continue;
        };
        if let Err(error) = outcome {
            failures.push(SecondaryFailure::new(LifecyclePhase::Finally, error));
        }
    }
    failures
}

/// Invokes the selected leaf on the synchronous path.
///
/// Returns the primary outcome — handler success, a boxed handler
/// failure, or the first failure that stopped dispatch (binding, before
/// hook, adapter, or a failed advance to the `Handler` phase) verbatim —
/// alongside every secondary failure in
/// deterministic execution order: after-hook failures first (reverse
/// registration order), then finally-hook failures (reverse registration
/// order). Secondaries never replace the primary outcome.
pub(crate) fn invoke(
    dispatch: SyncDispatch<'_>,
) -> (Result<SyncOutcome, CommandError>, Vec<SecondaryFailure>) {
    // Secondary failures (#209).
    let SyncDispatch {
        context,
        input,
        globals,
        services,
        hooks,
        sync_adapter,
        mode_rejection,
        output_mode,
    } = dispatch;
    // The primary outcome covers every exit from dispatch entry, including
    // the early failures before the handler can run; finally hooks below
    // close all of them. After hooks run only where a handler outcome
    // exists, inside this computation, and their failures are captured
    // here in execution order.
    let cancellation = context.cancellation_token();
    let mut after_failures = Vec::new();
    let primary = (|| {
        // Machine mode without the json feature fails before any
        // hook or handler (#20); finally hooks below still finalize.
        if let Some(error) = machine_feature_rejection(output_mode) {
            return Err(error);
        }
        // Global binding runs before the mode check, exactly as on
        // the asynchronous path (#215): a binding failure is the
        // primary outcome even when the selected leaf has no
        // synchronous adapter.
        let bound = globals.map(|group| (group.bind)(input)).transpose()?;
        let adapter = sync_adapter.ok_or_else(|| {
            CommandError::general(mode_rejection.unwrap_or_else(|| {
                // One named diagnostic everywhere; the
                // precomputed tree-path message adds "(async handler)".
                let leaf = context
                    .command_path()
                    .last()
                    .map(String::as_str)
                    .unwrap_or_else(|| context.identity().name());
                format!(
                    "command `{leaf}` requires an async execution path beyond the minimal sync executor"
                )
            }))
        })?;
        // Cooperative cancellation is observed before any participating
        // work runs: an already-cancelled invocation runs no before hooks
        // or handler, and the cancellation is the primary failure.
        if cancellation.is_cancelled() {
            return Err(CommandError::general("invocation cancelled"));
        }
        // Before hooks run after parsing and global binding, before the
        // handler; any failure is the primary failure and the handler
        // never runs.
        run_before_hooks_sync(hooks, services, &cancellation)?;
        // A before hook may have requested cancellation while succeeding;
        // the handler is then skipped exactly like at dispatch entry.
        if cancellation.is_cancelled() {
            return Err(CommandError::general("invocation cancelled"));
        }
        // No handler outcome exists yet, so a failed advance stops
        // dispatch as the primary failure, exactly like a before-hook
        // failure above: the handler and the after hooks never run, and
        // the finally hooks below still close the invocation (#305).
        advance_phase(context, LifecyclePhase::Handler)?;
        let returned = adapter(input, bound, services, cancellation.clone(), output_mode);
        // The handler outcome now exists, which is the `After` boundary:
        // after hooks observe it in reverse registration order here. The
        // primary outcome is returned verbatim below; after failures are
        // secondary and never replace it. A failed advance here is
        // likewise secondary — recorded first, in execution order — and
        // the handler outcome is preserved verbatim (#209, #305).
        let mut failures = Vec::new();
        if let Err(error) = advance_phase(context, LifecyclePhase::After) {
            failures.push(SecondaryFailure::new(LifecyclePhase::After, error));
        }
        failures.extend(run_after_hooks_sync(hooks, services, &cancellation));
        after_failures = failures;
        returned.map(SyncOutcome::Returned)
    })();
    // Deterministic secondary order: after failures (execution order),
    // then finally failures (execution order). Neither replaces the
    // primary outcome computed above. A failed advance to `Finally` is
    // recorded before the finally hooks it precedes, and the finally
    // hooks still run (#305).
    let mut secondary = after_failures;
    if let Err(error) = advance_phase(context, LifecyclePhase::Finally) {
        secondary.push(SecondaryFailure::new(LifecyclePhase::Finally, error));
    }
    secondary.extend(run_finally_hooks_sync(hooks, services, &cancellation));
    (primary, secondary)
}

/// Invokes the selected leaf on the asynchronous path.
///
/// An async adapter is polled (through the caller's executor, never here);
/// a sync-only leaf runs inline. A leaf with neither adapter is rejected
/// rather than silently switching modes.
pub(crate) async fn invoke_async(
    dispatch: AsyncDispatch<'_>,
) -> (Result<SyncOutcome, CommandError>, Vec<SecondaryFailure>) {
    let AsyncDispatch {
        context,
        input,
        globals,
        services,
        hooks,
        sync_adapter,
        async_adapter,
        output_mode,
    } = dispatch;
    let cancellation = context.cancellation_token();
    // Same structure as the synchronous path: the primary outcome covers
    // every exit from dispatch entry, after hooks run only where a handler
    // outcome exists inside this computation (capturing their failures in
    // execution order), and finally hooks below close every path. The
    // returned pair is (primary, secondaries after-then-finally).
    let (primary, mut secondary) = async {
        // Same feature-off gate as the synchronous path (#20).
        if let Some(error) = machine_feature_rejection(output_mode) {
            return (Err(error), Vec::new());
        }
        let bound = match globals.map(|group| (group.bind)(input)).transpose() {
            Ok(bound) => bound,
            Err(error) => return (Err(error), Vec::new()),
        };
        // Resolve the one handler this path will run up front: the async
        // adapter wins when present, a sync-only leaf falls back inline,
        // and a leaf with neither is rejected here — before cancellation
        // and before hooks, exactly where the both-missing check ran.
        // Resolving a single `Handler` now leaves no unreachable branch
        // at the call below (#306).
        enum Handler {
            Async(AsyncAdapter),
            Sync(SyncAdapter),
        }
        let handler = match (async_adapter, sync_adapter) {
            (Some(adapter), _) => Handler::Async(adapter),
            (None, Some(adapter)) => Handler::Sync(adapter),
            (None, None) => {
                return (
                    Err(CommandError::general(
                        "command requires an execution path beyond the minimal async executor",
                    )),
                    Vec::new(),
                );
            }
        };
        // Same cooperative cancellation boundary as the synchronous path:
        // an already-cancelled invocation runs no before hooks or handler.
        if cancellation.is_cancelled() {
            return (
                Err(CommandError::general("invocation cancelled")),
                Vec::new(),
            );
        }
        // Same before-hook boundary as the synchronous path: registration
        // order, first failure is primary and prevents the handler.
        if let Err(error) = run_before_hooks_async(hooks, services, &cancellation).await {
            return (Err(error), Vec::new());
        }
        // A before hook may have requested cancellation while succeeding;
        // the handler is then skipped exactly like at dispatch entry.
        if cancellation.is_cancelled() {
            return (
                Err(CommandError::general("invocation cancelled")),
                Vec::new(),
            );
        }
        // No handler outcome exists yet, so a failed advance stops
        // dispatch as the primary failure, exactly like a before-hook
        // failure above: the handler and the after hooks never run, and
        // the finally hooks below still close the invocation (#305).
        if let Err(error) = advance_phase(context, LifecyclePhase::Handler) {
            return (Err(error), Vec::new());
        }
        let returned = match handler {
            Handler::Async(adapter) => {
                adapter(input, bound, services, cancellation.clone(), output_mode).await
            }
            Handler::Sync(adapter) => {
                adapter(input, bound, services, cancellation.clone(), output_mode)
            }
        };
        // Same `After` boundary as the synchronous path: the handler
        // outcome exists for both adapter kinds once either returns, so
        // after hooks observe it in reverse registration order here too.
        // Their failures are secondary and never replace the primary.
        // A failed advance here is likewise secondary — recorded first,
        // in execution order — and the handler outcome is preserved
        // verbatim (#209, #305).
        let mut after_failures = Vec::new();
        if let Err(error) = advance_phase(context, LifecyclePhase::After) {
            after_failures.push(SecondaryFailure::new(LifecyclePhase::After, error));
        }
        after_failures.extend(run_after_hooks_async(hooks, services, &cancellation).await);
        (returned.map(SyncOutcome::Returned), after_failures)
    }
    .await;
    // A failed advance to `Finally` is recorded before the finally
    // hooks it precedes, and the finally hooks still run (#305).
    if let Err(error) = advance_phase(context, LifecyclePhase::Finally) {
        secondary.push(SecondaryFailure::new(LifecyclePhase::Finally, error));
    }
    secondary.extend(run_finally_hooks_async(hooks, services, &cancellation).await);
    (primary, secondary)
}

#[cfg(test)]
mod tests;
