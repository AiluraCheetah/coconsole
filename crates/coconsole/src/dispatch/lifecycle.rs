//! Phase advancement, cancellation gate, and secondary-failure
//! recording shared by the sync and async dispatch paths.

use crate::core_contracts::{
    error::CommandError,
    lifecycle::{CancellationToken, ExecutionContext, LifecyclePhase},
    outcome::SecondaryFailure,
};
use crate::text_output::OutputMode;

/// Feature-off rejection for a resolved machine mode: with
/// the `json` feature absent, machine mode is unavailable, so a
/// per-call `Machine` selection fails before before-hooks and the
/// handler (finally hooks still finalize, as for a globals-binding
/// failure), exit 1 with a text diagnostic. The command layer is
/// evaluated before this gate during resolution, so a
/// `machine = false` leaf resolves text and never lands here.
pub(super) fn machine_feature_rejection(mode: OutputMode) -> Option<CommandError> {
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
pub(super) fn advance_phase(
    context: &mut ExecutionContext,
    target: LifecyclePhase,
) -> Result<(), CommandError> {
    // Secondary-failure precedence (see module doc).
    if context.set_phase(target) {
        Ok(())
    } else {
        Err(CommandError::general(format!(
            "failed to advance dispatch phase from {:?} to {target:?}",
            context.phase()
        )))
    }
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
/// Cooperative-cancellation gate: a cancelled invocation is the primary
/// failure and no further participating work runs.
pub(super) fn check_not_cancelled(cancellation: &CancellationToken) -> Result<(), CommandError> {
    if cancellation.is_cancelled() {
        Err(CommandError::general("invocation cancelled"))
    } else {
        Ok(())
    }
}

/// Advances the phase for a secondary boundary: a failed advance replaces
/// nothing and is recorded first in execution order.
pub(super) fn advance_secondary(
    context: &mut ExecutionContext,
    phase: LifecyclePhase,
    failures: &mut Vec<SecondaryFailure>,
) {
    if let Err(error) = advance_phase(context, phase) {
        failures.push(SecondaryFailure::new(phase, error));
    }
}
