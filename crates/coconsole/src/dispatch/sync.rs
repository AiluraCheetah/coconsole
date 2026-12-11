//! Synchronous leaf invocation.

use crate::core_contracts::{
    error::CommandError,
    lifecycle::{HookKind, LifecyclePhase},
    outcome::SecondaryFailure,
};
use crate::execution::SyncOutcome;

use super::SyncDispatch;
use super::hooks::{run_before_hooks_sync, run_secondary_hooks_sync};
use super::lifecycle::{
    advance_phase, advance_secondary, check_not_cancelled, machine_feature_rejection,
};

pub(crate) fn invoke(
    dispatch: SyncDispatch<'_>,
) -> (Result<SyncOutcome, CommandError>, Vec<SecondaryFailure>) {
    // Secondary failures.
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
        // hook or handler; finally hooks below still finalize.
        if let Some(error) = machine_feature_rejection(output_mode) {
            return Err(error);
        }
        // Global binding runs before the mode check, exactly as on
        // the asynchronous path: a binding failure is the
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
        check_not_cancelled(&cancellation)?;
        // Before hooks run after parsing and global binding, before the
        // handler; any failure is the primary failure and the handler
        // never runs.
        run_before_hooks_sync(hooks, services, &cancellation)?;
        // A before hook may have requested cancellation while succeeding;
        // the handler is then skipped exactly like at dispatch entry.
        check_not_cancelled(&cancellation)?;
        // No handler outcome exists yet, so a failed advance stops
        // dispatch as the primary failure, exactly like a before-hook
        // failure above: the handler and the after hooks never run, and
        // the finally hooks below still close the invocation.
        advance_phase(context, LifecyclePhase::Handler)?;
        let returned = adapter(input, bound, services, cancellation.clone(), output_mode);
        // The handler outcome now exists, which is the `After` boundary:
        // after hooks observe it in reverse registration order here. The
        // primary outcome is returned verbatim below; after failures are
        // secondary and never replace it. A failed advance here is
        // likewise secondary — recorded first, in execution order — and
        // the handler outcome is preserved verbatim.
        let mut failures = Vec::new();
        advance_secondary(context, LifecyclePhase::After, &mut failures);
        failures.extend(run_secondary_hooks_sync(
            hooks,
            services,
            &cancellation,
            HookKind::After,
            LifecyclePhase::After,
        ));
        after_failures = failures;
        returned.map(SyncOutcome::Returned)
    })();
    // Deterministic secondary order: after failures (execution order),
    // then finally failures (execution order). Neither replaces the
    // primary outcome computed above. A failed advance to `Finally` is
    // recorded before the finally hooks it precedes, and the finally
    // hooks still run.
    let mut secondary = after_failures;
    advance_secondary(context, LifecyclePhase::Finally, &mut secondary);
    secondary.extend(run_secondary_hooks_sync(
        hooks,
        services,
        &cancellation,
        HookKind::Finally,
        LifecyclePhase::Finally,
    ));
    (primary, secondary)
}
