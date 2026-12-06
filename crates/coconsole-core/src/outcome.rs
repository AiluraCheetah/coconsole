//! Normalized command result contracts.
//!
//! These types distinguish successful values, classified failures, and explicit
//! exit outcomes without binding to terminal output, JSON rendering, or stderr
//! framing.
//!
//! The approved native return shapes (`()`, `String`, `ExitCode`) and the
//! compatible `Result<T, E>` shape are represented as contract-level cases.
//! Rendering, output traits, and stderr/error-object framing are intentionally
//! out of scope.

use std::process::ExitCode;

use crate::error::{CommandError, CommandErrorKind};

/// The compatible command result shape: a value or a classified command failure.
///
/// This aliases the standard `Result` so callers can use ordinary `?`,
/// `Ok(...)`, and `Err(...)` without learning a framework-specific result type.
pub type CommandResult<T> = Result<T, CommandError>;

/// Normalized outcome of a command invocation.
///
/// This contract separates the cases required by the runtime specification:
/// - a successful value (`()`, `String`, or another value),
/// - an explicit exit status (`ExitCode` / custom process status),
/// - a classified failure (invalid usage, general failure, or custom failure).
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
    /// Returns `true` when the outcome is a success value.
    pub fn is_success(&self) -> bool {
        matches!(self, Self::Success(_))
    }

    /// Returns `true` when the outcome is an explicit exit status.
    pub fn is_explicit_exit(&self) -> bool {
        matches!(self, Self::ExplicitExit(_))
    }

    /// Returns `true` when the outcome is a classified failure.
    pub fn is_failure(&self) -> bool {
        matches!(self, Self::Failure(_))
    }

    /// Returns the classified failure, if any.
    pub fn failure(&self) -> Option<&CommandError> {
        match self {
            Self::Failure(err) => Some(err),
            Self::Success(_) | Self::ExplicitExit(_) => None,
        }
    }

    /// Returns the failure category when the outcome is a classified failure.
    pub fn failure_kind(&self) -> Option<CommandErrorKind> {
        self.failure().map(CommandError::kind)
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

#[cfg(test)]
mod tests {
    use super::{CommandOutcome, CommandResult};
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

        assert!(success.is_success());
        assert!(!success.is_failure());
        assert!(!success.is_explicit_exit());

        assert!(invalid_usage.is_failure());
        assert_eq!(
            invalid_usage.failure_kind(),
            Some(CommandErrorKind::InvalidUsage)
        );
        assert_eq!(
            invalid_usage.failure().map(CommandError::exit_code),
            Some(2)
        );

        assert!(general_failure.is_failure());
        assert_eq!(
            general_failure.failure_kind(),
            Some(CommandErrorKind::GeneralFailure)
        );
        assert_eq!(
            general_failure.failure().map(CommandError::exit_code),
            Some(1)
        );

        assert!(explicit_exit.is_explicit_exit());
        assert!(!explicit_exit.is_success());
        assert!(!explicit_exit.is_failure());
    }

    #[test]
    fn models_native_return_shapes_without_rendering() {
        let unit: CommandOutcome<()> = ().into();
        let text: CommandOutcome<String> = String::from("hello").into();
        let exit = CommandOutcome::<()>::ExplicitExit(ExitCode::from(23));

        assert!(unit.is_success());
        assert!(matches!(text, CommandOutcome::Success(ref value) if value == "hello"));
        assert!(exit.is_explicit_exit());

        // No JSON/result rendering is required to construct or inspect outcomes.
        let _ = (unit, text, exit);
    }

    #[test]
    fn compatible_result_shape_maps_to_success_or_classified_failure() {
        let ok: CommandResult<String> = Ok(String::from("done"));
        let invalid: CommandResult<String> = Err(CommandError::invalid_usage("bad flag"));
        let general: CommandResult<String> = Err(CommandError::general("broken"));

        let ok_outcome: CommandOutcome<String> = ok.into();
        let invalid_outcome: CommandOutcome<String> = invalid.into();
        let general_outcome: CommandOutcome<String> = general.into();

        assert!(matches!(ok_outcome, CommandOutcome::Success(ref value) if value == "done"));
        assert_eq!(
            invalid_outcome.failure_kind(),
            Some(CommandErrorKind::InvalidUsage)
        );
        assert_eq!(
            general_outcome.failure_kind(),
            Some(CommandErrorKind::GeneralFailure)
        );
    }

    #[test]
    fn explicit_exit_codes_are_distinct_from_failures() {
        let explicit_zero = CommandOutcome::<()>::ExplicitExit(ExitCode::from(0));
        let explicit_custom = CommandOutcome::<()>::ExplicitExit(ExitCode::from(23));
        let custom_failure =
            CommandOutcome::<()>::Failure(CommandError::custom(23, "policy rejected"));

        assert!(explicit_zero.is_explicit_exit());
        assert!(explicit_custom.is_explicit_exit());
        assert!(custom_failure.is_failure());
        assert_eq!(
            custom_failure.failure_kind(),
            Some(CommandErrorKind::Custom(23))
        );
    }
}
