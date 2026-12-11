//! Asynchronous leaf invocation.

use crate::core_contracts::{
    error::CommandError,
    lifecycle::{HookKind, LifecyclePhase},
    outcome::SecondaryFailure,
};
use crate::execution::{AsyncAdapter, SyncAdapter, SyncOutcome};

use super::AsyncDispatch;
use super::hooks::{run_before_hooks_async, run_secondary_hooks_async};
use super::lifecycle::{
    advance_phase, advance_secondary, check_not_cancelled, machine_feature_rejection,
};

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
        // Same feature-off gate as the synchronous path.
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
        // at the call below.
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
        if let Err(error) = check_not_cancelled(&cancellation) {
            return (Err(error), Vec::new());
        }
        // Same before-hook boundary as the synchronous path: registration
        // order, first failure is primary and prevents the handler.
        if let Err(error) = run_before_hooks_async(hooks, services, &cancellation).await {
            return (Err(error), Vec::new());
        }
        // A before hook may have requested cancellation while succeeding;
        // the handler is then skipped exactly like at dispatch entry.
        if let Err(error) = check_not_cancelled(&cancellation) {
            return (Err(error), Vec::new());
        }
        // No handler outcome exists yet, so a failed advance stops
        // dispatch as the primary failure, exactly like a before-hook
        // failure above: the handler and the after hooks never run, and
        // the finally hooks below still close the invocation.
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
        // verbatim.
        let mut after_failures = Vec::new();
        advance_secondary(context, LifecyclePhase::After, &mut after_failures);
        after_failures.extend(
            run_secondary_hooks_async(
                hooks,
                services,
                &cancellation,
                HookKind::After,
                LifecyclePhase::After,
            )
            .await,
        );
        (returned.map(SyncOutcome::Returned), after_failures)
    }
    .await;
    // A failed advance to `Finally` is recorded before the finally
    // hooks it precedes, and the finally hooks still run.
    advance_secondary(context, LifecyclePhase::Finally, &mut secondary);
    secondary.extend(
        run_secondary_hooks_async(
            hooks,
            services,
            &cancellation,
            HookKind::Finally,
            LifecyclePhase::Finally,
        )
        .await,
    );
    (primary, secondary)
}
