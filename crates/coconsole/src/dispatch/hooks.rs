//! Before/secondary hook runners for both dispatch paths.

use crate::core_contracts::error::CommandError;
use crate::core_contracts::lifecycle::{CancellationToken, HookKind, LifecyclePhase};
use crate::core_contracts::outcome::SecondaryFailure;
use coconsole_container::FrozenServices;

use crate::HookSet;

/// Runs registered before hooks in registration order on the synchronous
/// path, resolving their parameters from the frozen registry.
///
/// The first failure stops dispatch: later hooks never run and the caller
/// never invokes the handler. An asynchronous before hook cannot run here —
/// the synchronous path owns no executor and polling it would silently
/// switch modes — so it is rejected by name without being polled, exactly
/// like an asynchronous handler on this path.
pub(super) fn run_before_hooks_sync(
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
pub(super) async fn run_before_hooks_async(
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

/// Run the registered hooks of one secondary kind (`After` or `Finally`)
/// in reverse registration order on the synchronous path, resolving their
/// parameters from the frozen registry.
///
/// Secondary hooks never replace the primary outcome: a failing hook
/// neither changes it nor skips the remaining hooks — its failure is
/// collected and returned as a secondary failure, in execution
/// order, tagged with `phase`. An asynchronous hook of this kind cannot
/// run here — the synchronous path owns no executor and polling it would
/// silently switch modes, while rejecting it would replace the primary
/// outcome — so it is skipped without being polled (it does not run, so
/// it reports no failure) and the remaining synchronous hooks still run.
/// Callers run the `Finally` kind last, after the primary outcome is
/// known, on success and on every failure path alike.
pub(super) fn run_secondary_hooks_sync(
    hooks: Option<&HookSet>,
    services: Option<&FrozenServices>,
    cancellation: &CancellationToken,
    kind: HookKind,
    phase: LifecyclePhase,
) -> Vec<SecondaryFailure> {
    let mut failures = Vec::new();
    let Some(hooks) = hooks else {
        return failures;
    };
    for entry in hooks
        .entries()
        .iter()
        .rev()
        .filter(|entry| entry.kind() == kind)
    {
        if let Some(adapter) = entry.sync_adapter()
            && let Err(error) = adapter(services, cancellation.clone())
        {
            failures.push(SecondaryFailure::new(phase, error));
        }
    }
    failures
}

/// Run the registered hooks of one secondary kind (`After` or `Finally`)
/// in reverse registration order on the asynchronous path: synchronous
/// hooks run inline on the polling thread, asynchronous hooks are awaited
/// through the caller's executor. The contract matches the synchronous
/// path exactly — every hook of the kind runs, and no failure replaces
/// the primary outcome: failures are collected in execution order as
/// secondary failures, tagged with `phase`.
pub(super) async fn run_secondary_hooks_async(
    hooks: Option<&HookSet>,
    services: Option<&FrozenServices>,
    cancellation: &CancellationToken,
    kind: HookKind,
    phase: LifecyclePhase,
) -> Vec<SecondaryFailure> {
    let mut failures = Vec::new();
    let Some(hooks) = hooks else {
        return failures;
    };
    for entry in hooks
        .entries()
        .iter()
        .rev()
        .filter(|entry| entry.kind() == kind)
    {
        let outcome = if let Some(adapter) = entry.sync_adapter() {
            adapter(services, cancellation.clone())
        } else if let Some(adapter) = entry.async_adapter() {
            adapter(services, cancellation.clone()).await
        } else {
            continue;
        };
        if let Err(error) = outcome {
            failures.push(SecondaryFailure::new(phase, error));
        }
    }
    failures
}
