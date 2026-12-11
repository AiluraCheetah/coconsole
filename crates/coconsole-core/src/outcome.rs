//! Normalized command result contracts.
//!
//! These types distinguish successful values, classified failures, and explicit
//! exit outcomes without binding to terminal output, JSON rendering, or stderr
//! framing.
//!
//! The native return shapes (`()`, `String`, `ExitCode`) and the compatible
//! `Result<T, E>` shape are represented as cases. Rendering, output traits,
//! and stderr/error-object framing are outside this module.

use std::process::ExitCode;

use crate::error::CommandError;
use crate::lifecycle::LifecyclePhase;

/// Normalized outcome of a command invocation.
///
/// This contract separates:
/// - A successful value (`()`, `String`, or another value).
/// - An explicit exit status (`ExitCode` or a custom process status).
/// - A classified failure (invalid usage, general failure, or custom failure).
///
/// It does not render JSON, write to streams, or decide output/error framing.
#[derive(Debug)]
pub enum CommandOutcome<V = ()> {
    /// The command completed successfully with a value.
    Success(V),
    /// The command completed with an explicit process exit status.
    ExplicitExit(ExitCode),
    /// The command failed with a classified error.
    Failure(CommandError),
}

impl<V> CommandOutcome<V> {
    /// Returns the classified failure, if any.
    pub fn failure(&self) -> Option<&CommandError> {
        match self {
            Self::Failure(err) => Some(err),
            Self::Success(_) | Self::ExplicitExit(_) => None,
        }
    }
}

impl From<()> for CommandOutcome<()> {
    fn from((): ()) -> Self {
        Self::Success(())
    }
}

impl From<String> for CommandOutcome<String> {
    fn from(value: String) -> Self {
        Self::Success(value)
    }
}

impl From<ExitCode> for CommandOutcome<()> {
    fn from(code: ExitCode) -> Self {
        Self::ExplicitExit(code)
    }
}

impl<V> From<Result<V, CommandError>> for CommandOutcome<V> {
    fn from(result: Result<V, CommandError>) -> Self {
        match result {
            Ok(value) => Self::Success(value),
            Err(err) => Self::Failure(err),
        }
    }
}

/// A secondary failure reported during after/finalization work.
///
/// Secondary failures are reported without replacing the primary command
/// outcome. Within one invocation they are held in deterministic
/// execution order: after-hook failures first (reverse registration
/// order), then finally-hook failures (reverse registration order).
#[derive(Debug)]
pub struct SecondaryFailure {
    /// The lifecycle phase that reported this secondary failure.
    phase: LifecyclePhase,
    /// The reported secondary error.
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

#[cfg(test)]
mod tests {

    use super::CommandOutcome;
    use crate::error::{CommandError, CommandErrorKind};
    use std::process::ExitCode;

    #[test]
    fn distinguishes_success_invalid_usage_general_failure_and_explicit_exit() {
        let success = CommandOutcome::Success(());
        let invalid_usage: CommandOutcome<()> =
            CommandOutcome::Failure(CommandError::invalid_usage("missing required argument"));
        let general_failure: CommandOutcome<()> =
            CommandOutcome::Failure(CommandError::general("backend unavailable"));
        let explicit_exit = CommandOutcome::<()>::ExplicitExit(ExitCode::from(7));

        assert!(matches!(success, CommandOutcome::Success(())));
        assert!(success.failure().is_none());
        assert!(!matches!(success, CommandOutcome::ExplicitExit(_)));

        assert!(invalid_usage.failure().is_some());
        assert_eq!(
            invalid_usage.failure().map(CommandError::kind),
            Some(CommandErrorKind::InvalidUsage)
        );
        assert_eq!(
            invalid_usage.failure().map(CommandError::exit_code),
            Some(2)
        );

        assert!(general_failure.failure().is_some());
        assert_eq!(
            general_failure.failure().map(CommandError::kind),
            Some(CommandErrorKind::GeneralFailure)
        );
        assert_eq!(
            general_failure.failure().map(CommandError::exit_code),
            Some(1)
        );

        assert!(matches!(explicit_exit, CommandOutcome::ExplicitExit(_)));
        assert!(!matches!(explicit_exit, CommandOutcome::Success(_)));
        assert!(explicit_exit.failure().is_none());
    }

    #[test]
    fn compatible_result_shape_maps_to_success_or_classified_failure() {
        let ok: Result<String, CommandError> = Ok(String::from("done"));
        let invalid: Result<String, CommandError> = Err(CommandError::invalid_usage("bad flag"));
        let general: Result<String, CommandError> = Err(CommandError::general("broken"));

        let ok_outcome: CommandOutcome<String> = ok.into();
        let invalid_outcome: CommandOutcome<String> = invalid.into();
        let general_outcome: CommandOutcome<String> = general.into();

        assert!(matches!(ok_outcome, CommandOutcome::Success(ref value) if value == "done"));
        assert_eq!(
            invalid_outcome.failure().map(CommandError::kind),
            Some(CommandErrorKind::InvalidUsage)
        );
        assert_eq!(
            general_outcome.failure().map(CommandError::kind),
            Some(CommandErrorKind::GeneralFailure)
        );
    }

    #[test]
    fn explicit_exit_codes_are_distinct_from_failures() {
        let explicit_zero = CommandOutcome::<()>::ExplicitExit(ExitCode::from(0));
        let explicit_custom = CommandOutcome::<()>::ExplicitExit(ExitCode::from(23));
        let custom_failure =
            CommandOutcome::<()>::Failure(CommandError::custom(23, "policy rejected").unwrap());

        assert!(matches!(explicit_zero, CommandOutcome::ExplicitExit(_)));
        assert!(matches!(explicit_custom, CommandOutcome::ExplicitExit(_)));
        assert!(custom_failure.failure().is_some());
        assert_eq!(
            custom_failure.failure().map(CommandError::kind),
            Some(CommandErrorKind::Custom(23))
        );
    }
}
