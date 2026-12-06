//! Minimal typed failures for caller-visible command error categories.
//!
//! These contracts classify failures without choosing stderr framing, machine
//! error fields, termination behavior, or panic handling.
//!
//! Exit-code mapping follows SPEC-17:
//! - invalid usage => 2
//! - general failure => 1
//! - custom code => caller-provided code (permitted)

use core::fmt;
use std::error::Error;

/// Caller-visible category for a command failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum CommandErrorKind {
    /// Invalid input or usage.
    InvalidUsage,
    /// General execution failure.
    GeneralFailure,
    /// A permitted custom exit code.
    Custom(u16),
}

impl CommandErrorKind {
    /// Exit code associated with this category.
    pub fn exit_code(self) -> u16 {
        match self {
            CommandErrorKind::InvalidUsage => 2,
            CommandErrorKind::GeneralFailure => 1,
            CommandErrorKind::Custom(code) => code,
        }
    }
}

/// A minimal typed command failure.
///
/// The error retains an optional source for diagnostics without fixing machine
/// fields or output framing.
#[derive(Debug)]
pub struct CommandError {
    kind: CommandErrorKind,
    message: String,
    source: Option<Box<dyn Error + Send + Sync + 'static>>,
}

impl CommandError {
    /// Creates an invalid-usage failure.
    pub fn invalid_usage(message: impl Into<String>) -> Self {
        Self {
            kind: CommandErrorKind::InvalidUsage,
            message: message.into(),
            source: None,
        }
    }

    /// Creates a general failure.
    pub fn general(message: impl Into<String>) -> Self {
        Self {
            kind: CommandErrorKind::GeneralFailure,
            message: message.into(),
            source: None,
        }
    }

    /// Creates a failure with a permitted custom exit code.
    pub fn custom(code: u16, message: impl Into<String>) -> Self {
        Self {
            kind: CommandErrorKind::Custom(code),
            message: message.into(),
            source: None,
        }
    }

    /// Attaches an optional underlying cause.
    pub fn with_source(mut self, source: impl Error + Send + Sync + 'static) -> Self {
        self.source = Some(Box::new(source));
        self
    }

    /// Returns the failure category.
    pub fn kind(&self) -> CommandErrorKind {
        self.kind
    }

    /// Returns the exit code for this failure.
    pub fn exit_code(&self) -> u16 {
        self.kind.exit_code()
    }

    /// Returns the human-readable message.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for CommandError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.source
            .as_ref()
            .map(|source| source.as_ref() as &(dyn Error + 'static))
    }
}

#[cfg(test)]
mod tests {
    use super::{CommandError, CommandErrorKind};
    use std::error::Error;

    #[test]
    fn distinguishes_invalid_usage_from_general_failure() {
        let usage = CommandError::invalid_usage("missing required argument");
        let general = CommandError::general("backend unavailable");

        assert_eq!(usage.kind(), CommandErrorKind::InvalidUsage);
        assert_eq!(general.kind(), CommandErrorKind::GeneralFailure);
        assert_eq!(usage.exit_code(), 2);
        assert_eq!(general.exit_code(), 1);
    }

    #[test]
    fn demonstrates_custom_code_handling_at_contract_boundary() {
        let custom = CommandError::custom(7, "policy rejected");

        assert_eq!(custom.kind(), CommandErrorKind::Custom(7));
        assert_eq!(custom.exit_code(), 7);
        assert_eq!(custom.message(), "policy rejected");
    }

    #[test]
    fn retains_optional_cause_without_fixing_machine_fields() {
        #[derive(Debug)]
        struct Underlying;

        impl core::fmt::Display for Underlying {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.write_str("underlying")
            }
        }

        impl std::error::Error for Underlying {}

        let err = CommandError::general("failed").with_source(Underlying);
        assert!(err.source().is_some());
        assert_eq!(err.to_string(), "failed");
    }
}
