//! Lifecycle boundaries for command dispatch.
//!
//! These contracts name the agreed dispatch phases and preserve the distinction
//! between a primary command outcome and secondary finalization failures.
//! They do not schedule or invoke hooks, start a runtime, convert panics to
//! ordinary results, or decide output/finalization ordering.
//!
//! Scope notes:
//! - Cancellation is cooperative (SPEC-14); this module does not model
//!   interruption of blocking code or promise hook execution after abrupt
//!   termination.
//! - Panics retain natural Rust behavior and are not represented as command
//!   errors here.

use crate::error::CommandError;
use crate::outcome::CommandOutcome;

/// Agreed dispatch phase boundaries.
///
/// Ordering rules are defined by the runtime contract (before hooks in
/// registration order; after/finally in reverse). This enum names the phases
/// without implementing dispatch.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum LifecyclePhase {
    /// Before hooks run before the handler.
    Before,
    /// The command handler executes.
    Handler,
    /// After hooks observe the handler result.
    After,
    /// Finalization runs cleanup/finally work.
    Finally,
}

/// A secondary failure reported during after/finalization work.
///
/// Secondary failures are reported without replacing the primary command
/// outcome.
#[derive(Debug)]
pub struct SecondaryFailure {
    phase: LifecyclePhase,
    error: CommandError,
}

impl SecondaryFailure {
    /// Records a secondary failure from the given lifecycle phase.
    pub fn new(phase: LifecyclePhase, error: CommandError) -> Self {
        Self { phase, error }
    }

    /// The phase that reported this secondary failure.
    pub fn phase(&self) -> LifecyclePhase {
        self.phase
    }

    /// The reported secondary error.
    pub fn error(&self) -> &CommandError {
        &self.error
    }
}

/// Final command outcome after lifecycle finalization.
///
/// The primary outcome is preserved for observation; secondary finalization
/// failures are reported alongside it without replacing it.
#[derive(Debug)]
pub struct LifecycleOutcome<V = ()> {
    primary: CommandOutcome<V>,
    secondary: Vec<SecondaryFailure>,
}

impl<V> LifecycleOutcome<V> {
    /// Creates a finalized lifecycle outcome.
    pub fn new(primary: CommandOutcome<V>, secondary: Vec<SecondaryFailure>) -> Self {
        Self { primary, secondary }
    }

    /// The primary command outcome, observable without mutation.
    pub fn primary(&self) -> &CommandOutcome<V> {
        &self.primary
    }

    /// Secondary failures reported without replacing the primary outcome.
    pub fn secondary_failures(&self) -> &[SecondaryFailure] {
        &self.secondary
    }

    /// Returns `true` when no secondary failures were reported.
    pub fn has_no_secondary_failures(&self) -> bool {
        self.secondary.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{LifecycleOutcome, LifecyclePhase, SecondaryFailure};
    use crate::error::{CommandError, CommandErrorKind};
    use crate::outcome::CommandOutcome;

    #[test]
    fn names_agreed_dispatch_phases() {
        let phases = [
            LifecyclePhase::Before,
            LifecyclePhase::Handler,
            LifecyclePhase::After,
            LifecyclePhase::Finally,
        ];

        assert_eq!(phases[0], LifecyclePhase::Before);
        assert_eq!(phases[1], LifecyclePhase::Handler);
        assert_eq!(phases[2], LifecyclePhase::After);
        assert_eq!(phases[3], LifecyclePhase::Finally);
    }

    #[test]
    fn preserves_primary_success_when_cleanup_reports_secondary_failure() {
        let primary = CommandOutcome::Success(String::from("ok"));
        let secondary = vec![SecondaryFailure::new(
            LifecyclePhase::Finally,
            CommandError::general("cleanup failed"),
        )];

        let outcome = LifecycleOutcome::new(primary, secondary);

        assert!(matches!(
            outcome.primary(),
            CommandOutcome::Success(value) if value == "ok"
        ));
        assert_eq!(outcome.secondary_failures().len(), 1);
        assert_eq!(
            outcome.secondary_failures()[0].phase(),
            LifecyclePhase::Finally
        );
        assert_eq!(
            outcome.secondary_failures()[0].error().kind(),
            CommandErrorKind::GeneralFailure
        );
    }

    #[test]
    fn preserves_primary_failure_when_finalization_also_fails() {
        let primary = CommandOutcome::<()>::Failure(CommandError::general("handler failed"));
        let secondary = vec![
            SecondaryFailure::new(
                LifecyclePhase::After,
                CommandError::general("after hook failed"),
            ),
            SecondaryFailure::new(
                LifecyclePhase::Finally,
                CommandError::general("finally hook failed"),
            ),
        ];

        let outcome = LifecycleOutcome::new(primary, secondary);

        assert_eq!(
            outcome.primary().failure_kind(),
            Some(CommandErrorKind::GeneralFailure)
        );
        assert_eq!(
            outcome.primary().failure().map(CommandError::message),
            Some("handler failed")
        );
        assert_eq!(outcome.secondary_failures().len(), 2);
        assert_eq!(
            outcome.secondary_failures()[0].error().message(),
            "after hook failed"
        );
        assert_eq!(
            outcome.secondary_failures()[1].error().message(),
            "finally hook failed"
        );
    }

    #[test]
    fn represents_before_hook_failure_as_primary_without_handler_result() {
        // A before-hook failure prevents handler invocation; initiated hooks may
        // still be finalized and report secondary failures.
        let primary = CommandOutcome::<()>::Failure(CommandError::invalid_usage("bad input"));
        let secondary = vec![SecondaryFailure::new(
            LifecyclePhase::Finally,
            CommandError::general("cleanup failed"),
        )];

        let outcome = LifecycleOutcome::new(primary, secondary);

        assert_eq!(
            outcome.primary().failure_kind(),
            Some(CommandErrorKind::InvalidUsage)
        );
        assert!(!outcome.has_no_secondary_failures());
        assert_eq!(
            outcome.secondary_failures()[0].phase(),
            LifecyclePhase::Finally
        );
    }

    #[test]
    fn observes_primary_result_without_mutation() {
        let outcome =
            LifecycleOutcome::new(CommandOutcome::Success(String::from("value")), Vec::new());

        let observed: &CommandOutcome<String> = outcome.primary();
        let observed_again: &CommandOutcome<String> = outcome.primary();

        assert!(matches!(observed, CommandOutcome::Success(value) if value == "value"));
        assert!(matches!(observed_again, CommandOutcome::Success(value) if value == "value"));
        assert!(outcome.has_no_secondary_failures());
    }
}
