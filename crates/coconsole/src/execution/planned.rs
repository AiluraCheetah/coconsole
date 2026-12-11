//! Runtime-owned planned-command pipeline: prepare, authorize, then
//! simulate or apply through the core gate.

use crate::core_contracts::error::CommandError;
use crate::core_contracts::lifecycle::{
    Authorization, Plan, PlannedDecision, PlannedOutcome, confirmation_declined, planned_decision,
};

/// Confirmation callback for [`run_planned`]: asked with the prepared
/// plan, returns whether application may proceed.
pub type Confirmer<'a, P> = dyn FnMut(&P) -> Result<bool, CommandError> + 'a;

/// Runs one planned command through the runtime-owned pipeline: prepares an immutable plan,
/// authorizes it, then simulates or applies.
///
/// The pipeline owns the order and the policy; the closures own only the domain work:
/// - `prepare` runs first and must not mutate domain state — its failure is the outcome,
///   and nothing else runs.
/// - The core gate ([`planned_decision`]) decides from `authorization`. A dry run returns
///   `Simulated(simulate(&plan))` without evaluating protection or confirmation and without
///   applying — simulation has no domain side effects because apply never runs. A protection
///   error rejects the plan next; force never bypasses it.
/// - A plan that requires confirmation without it asks `confirm` when interaction is available:
///   no confirmer, a confirmer failure, or a declined prompt fails closed — nothing applies.
/// - Otherwise `apply` consumes the plan by value and receives the `authorization`, so force and
///   confirmed reach the domain's own conflict policy as inputs, never as handler-decided gates.
///
/// A handler declares `--dry-run`, `--yes`, and `--force` as ordinary flags, builds the
/// [`Authorization`] from them, and passes its prepare/simulate/apply steps here; the phase checks
/// happen inside dispatch exactly as for any handler. This pipeline is synchronous: an asynchronous
/// planned command composes the same core gate with its own awaited steps instead of calling this
/// function. Failures from any closure propagate verbatim as the primary outcome.
pub fn run_planned<P, S, T>(
    authorization: Authorization,
    prepare: impl FnOnce() -> Result<P, CommandError>,
    simulate: impl FnOnce(&P) -> Result<S, CommandError>,
    apply: impl FnOnce(P, Authorization) -> Result<T, CommandError>,
    confirm: Option<&mut Confirmer<'_, P>>,
) -> Result<PlannedOutcome<T, S>, CommandError>
where
    P: Plan,
{
    // Runtime-owned planned pipeline (#224).
    let plan = prepare()?;
    match planned_decision(&plan, authorization)? {
        PlannedDecision::Simulate => Ok(PlannedOutcome::Simulated(simulate(&plan)?)),
        PlannedDecision::ConfirmationRequired => {
            let Some(confirmer) = confirm else {
                return Err(CommandError::general(
                    "confirmation required but no confirmer is available",
                ));
            };
            if !confirmer(&plan)? {
                return Err(confirmation_declined());
            }
            Ok(PlannedOutcome::Applied(apply(plan, authorization)?))
        }
        PlannedDecision::Apply => Ok(PlannedOutcome::Applied(apply(plan, authorization)?)),
    }
}
