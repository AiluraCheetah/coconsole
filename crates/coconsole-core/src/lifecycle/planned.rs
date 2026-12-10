//! Planned execution: prepare → authorize → apply or simulate (#224).
//!
//! A planned command splits its work in two: domain code prepares an
//! immutable [`Plan`] without mutating domain state, and the runtime
//! alone decides what may happen to that plan under its authorization
//! policy — simulate it (dry-run), ask for confirmation, or apply it.
//! Handlers and domain code never decide dry-run, confirmation, or
//! force policy themselves; they supply the authorization inputs and
//! the plan, and [`planned_decision`] owns the gate.
//!
//! The gate order is fixed: a dry-run authorization simulates before
//! anything else is evaluated (simulation is read-only reporting of
//! the plan, so neither protection nor confirmation applies to it);
//! a protection error then blocks the plan before confirmation is
//! considered, and force never bypasses a protection; a plan that
//! requires confirmation and was not confirmed needs interaction —
//! non-interactively it fails closed with
//! [`confirmation_required`], interactively the caller asks through
//! its own confirmer and applies only on approval. Everything else
//! applies.
//!
//! This module decides; it does not invoke domain work, prompt, or
//! start a runtime. The synchronous pipeline that drives
//! prepare/simulate/apply closures through this gate lives in the
//! facade (`coconsole::run_planned`).

use crate::error::CommandError;
use crate::outcome::CommandResult;

/// Runtime-owned authorization inputs for one planned invocation.
///
/// The inputs are values, not policy: `dry_run` selects simulation,
/// `confirmed` records explicit confirmation (the conventional
/// `--yes`), `force` is passed through to apply for domain conflict
/// policy where the domain allows it, and `interactive` records
/// whether asking for confirmation is possible at all. A handler
/// typically builds this from its own parsed flags; the decision
/// taken from it is always [`planned_decision`]'s, never the
/// handler's. The default is the plain apply path with no grants:
/// not a dry run, not confirmed, no force, non-interactive.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct Authorization {
    dry_run: bool,
    confirmed: bool,
    force: bool,
    interactive: bool,
}

impl Authorization {
    /// Creates an authorization from its four policy inputs.
    pub const fn new(dry_run: bool, confirmed: bool, force: bool, interactive: bool) -> Self {
        Self {
            dry_run,
            confirmed,
            force,
            interactive,
        }
    }

    /// Simulation was requested (the conventional `--dry-run`): the
    /// plan is reported, never applied.
    pub const fn dry_run(&self) -> bool {
        self.dry_run
    }

    /// Explicit confirmation was already granted (the conventional
    /// `--yes`): a confirmation-requiring plan may apply without
    /// asking again.
    pub const fn confirmed(&self) -> bool {
        self.confirmed
    }

    /// Force was requested. This reaches apply unchanged for the
    /// domain's own conflict policy; it never bypasses a plan's
    /// protection error or the confirmation gate.
    pub const fn force(&self) -> bool {
        self.force
    }

    /// Interaction is available, so an unconfirmed plan that requires
    /// confirmation may be put to a confirmer instead of failing
    /// closed. The framework performs no terminal detection of its
    /// own: the caller that knows its channel supplies this input.
    pub const fn interactive(&self) -> bool {
        self.interactive
    }
}

/// An immutable prepared plan: the read-only result of preparation,
/// handed to simulation by reference and to apply by value.
///
/// Preparing a plan must not mutate domain state; anything a plan
/// describes happens only if apply runs. Plans are values held by
/// the caller between preparation and the runtime's decision, so a
/// plan can be inspected (simulated, confirmed against) without
/// being consumed, and only the decided apply path consumes it.
pub trait Plan {
    /// Whether applying this plan requires explicit confirmation
    /// when confirmation was not already granted.
    fn requires_confirmation(&self) -> bool {
        false
    }

    /// A hard protection error for this plan, when one applies.
    ///
    /// Protection is absolute: it blocks apply before confirmation
    /// is considered, and force never bypasses it. Simulation does
    /// not surface it — a dry run reports the plan as prepared.
    fn protection_error(&self) -> Option<CommandError> {
        None
    }
}

/// The runtime's decision for one prepared plan under one
/// [`Authorization`], made by [`planned_decision`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum PlannedDecision {
    /// Report the plan without applying it (dry-run).
    Simulate,
    /// The plan requires confirmation that was not granted, and
    /// interaction is available: ask, then apply only on approval.
    ConfirmationRequired,
    /// Apply the plan.
    Apply,
}

/// Failure for a confirmation-requiring plan invoked without
/// confirmation in non-interactive mode: nothing was applied.
pub fn confirmation_required() -> CommandError {
    CommandError::general("confirmation required: re-run with --yes in non-interactive mode")
}

/// Failure for a plan whose confirmation prompt was declined:
/// nothing was applied.
pub fn confirmation_declined() -> CommandError {
    CommandError::general("operation cancelled: confirmation declined")
}

/// Decides what may happen to `plan` under `authorization`.
///
/// Order: dry-run simulates first; then a protection error rejects
/// the plan (force never bypasses it); then an unconfirmed plan
/// that requires confirmation either needs interaction
/// ([`PlannedDecision::ConfirmationRequired`]) or, non-interactively,
/// fails with [`confirmation_required`]; everything else applies.
pub fn planned_decision<P: Plan + ?Sized>(
    plan: &P,
    authorization: Authorization,
) -> CommandResult<PlannedDecision> {
    if authorization.dry_run() {
        return Ok(PlannedDecision::Simulate);
    }
    if let Some(error) = plan.protection_error() {
        return Err(error);
    }
    if plan.requires_confirmation() && !authorization.confirmed() {
        return if authorization.interactive() {
            Ok(PlannedDecision::ConfirmationRequired)
        } else {
            Err(confirmation_required())
        };
    }
    Ok(PlannedDecision::Apply)
}

/// The outcome of one planned execution: the same packaged shape
/// whether the plan was simulated or applied.
///
/// `T` is the apply output and `S` the simulation view of the plan.
/// A consumer that serializes outcomes serializes this one enum for
/// both paths; the framework itself renders neither side.
#[derive(Debug)]
pub enum PlannedOutcome<T, S> {
    /// Dry-run: the plan was prepared and simulated; apply did not run.
    Simulated(S),
    /// The plan was authorized and applied.
    Applied(T),
}

impl<T, S> PlannedOutcome<T, S> {
    /// Returns `true` when the plan was simulated instead of applied.
    pub fn is_simulated(&self) -> bool {
        matches!(self, Self::Simulated(_))
    }

    /// Returns `true` when the plan was applied.
    pub fn is_applied(&self) -> bool {
        matches!(self, Self::Applied(_))
    }

    /// The simulation view, when the plan was simulated.
    pub fn simulated(&self) -> Option<&S> {
        match self {
            Self::Simulated(value) => Some(value),
            Self::Applied(_) => None,
        }
    }

    /// The apply output, when the plan was applied.
    pub fn applied(&self) -> Option<&T> {
        match self {
            Self::Simulated(_) => None,
            Self::Applied(value) => Some(value),
        }
    }
}
