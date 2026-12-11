//! Minimal typed failures for caller-visible command error categories.
//!
//! These contracts classify failures without choosing stderr framing, machine
//! error fields, termination behavior, or panic handling.
//!
//! Exit-code mapping:
//! - Invalid usage maps to `2`.
//! - General failure maps to `1`.
//! - A custom code maps to the caller-provided code. Custom codes
//!   are validated at construction against the per-platform range
//!   (06.14, D24-D26): `3..=127` on Unix and other non-Windows
//!   platforms, `3..=255` excluding `141` on Windows. Codes `0`,
//!   `1`, and `2` collide with the standard meanings and are
//!   rejected, as are the signal reserves (`128+n` on Unix — already
//!   above the maximum — and `141` on Windows).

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
        // Exit-code mapping follows SPEC-17.
        match self {
            CommandErrorKind::InvalidUsage => 2,
            CommandErrorKind::GeneralFailure => 1,
            CommandErrorKind::Custom(code) => code,
        }
    }
}

/// A custom exit code rejected at construction (06.14, D24-D26).
///
/// Carries the rejected code so the caller can report or remap it.
/// A custom code is valid only in the per-platform range: `3..=127`
/// on Unix and other non-Windows platforms, `3..=255` excluding
/// `141` on Windows. Codes `0`, `1`, and `2` are the standard
/// success, general-failure, and invalid-usage meanings; the code
/// above the platform maximum (including the Unix signal reserves
/// `128+n`) and Windows `141` are reserved.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct InvalidCustomCode {
    code: u16,
}

impl InvalidCustomCode {
    /// The rejected custom exit code.
    pub fn code(self) -> u16 {
        self.code
    }
}

impl fmt::Display for InvalidCustomCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid custom exit code: {}", self.code)
    }
}

impl Error for InvalidCustomCode {}

/// Whether `code` is a permitted custom exit code on a platform
/// with the given Windows-ness (D24-D26). Parameterized so both
/// platform rules are unit-proven on any host; construction passes
/// the host platform.
fn is_valid_custom_code(code: u16, windows: bool) -> bool {
    if windows {
        (3..=255).contains(&code) && code != 141
    } else {
        (3..=127).contains(&code)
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
    ///
    /// The code is validated at construction against the
    /// per-platform range (06.14, D24-D26): `3..=127` on Unix and
    /// other non-Windows platforms, `3..=255` excluding `141`
    /// (the Windows broken-pipe reserve) on Windows. The standard
    /// meanings `0` (success), `1` (general failure), and `2`
    /// (invalid usage), the Unix signal reserves `128+n`, and
    /// Windows `141` are rejected with [`InvalidCustomCode`]
    /// carrying the rejected code; an out-of-range or clashing
    /// code is never representable through this constructor.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use coconsole_core::error::CommandError;
    ///
    /// let custom = CommandError::custom(7, "policy rejected").unwrap();
    /// assert_eq!(custom.exit_code(), 7);
    ///
    /// let clash = CommandError::custom(1, "clashes with general failure").unwrap_err();
    /// assert_eq!(clash.code(), 1);
    /// ```
    pub fn custom(code: u16, message: impl Into<String>) -> Result<Self, InvalidCustomCode> {
        if !is_valid_custom_code(code, cfg!(windows)) {
            return Err(InvalidCustomCode { code });
        }
        Ok(Self {
            kind: CommandErrorKind::Custom(code),
            message: message.into(),
            source: None,
        })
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
    use super::{CommandError, CommandErrorKind, InvalidCustomCode, is_valid_custom_code};
    use std::error::Error;

    #[test]
    fn demonstrates_custom_code_handling_at_contract_boundary() {
        let custom = CommandError::custom(7, "policy rejected").unwrap();

        assert_eq!(custom.kind(), CommandErrorKind::Custom(7));
        assert_eq!(custom.exit_code(), 7);
        assert_eq!(custom.message(), "policy rejected");
    }

    #[test]
    fn unix_custom_range_is_3_to_127_including_signal_reserve_exclusion() {
        // D24/D26: Unix permits 3..=127; 0/1/2 clash with the
        // standard meanings and 128+n is the signal reserve.
        for code in [3, 7, 42, 127] {
            assert!(is_valid_custom_code(code, false), "unix valid {code}");
        }
        for code in [0, 1, 2, 128, 141, 255, 256, u16::MAX] {
            assert!(!is_valid_custom_code(code, false), "unix invalid {code}");
        }
    }

    #[test]
    fn windows_custom_range_is_3_to_255_excluding_141() {
        // D24/D26: Windows permits 3..=255 except the 141
        // broken-pipe reserve; 0/1/2 clash with the standard meanings.
        for code in [3, 7, 42, 128, 140, 142, 255] {
            assert!(is_valid_custom_code(code, true), "windows valid {code}");
        }
        for code in [0, 1, 2, 141, 256, u16::MAX] {
            assert!(!is_valid_custom_code(code, true), "windows invalid {code}");
        }
    }

    #[test]
    fn construction_rejects_clashing_and_out_of_range_codes_on_this_platform() {
        for code in [0, 1, 2, 256, u16::MAX] {
            let invalid = CommandError::custom(code, "policy rejected").unwrap_err();
            assert_eq!(invalid, InvalidCustomCode { code });
            assert_eq!(invalid.code(), code);
            assert_eq!(
                invalid.to_string(),
                format!("invalid custom exit code: {code}")
            );
        }
        #[cfg(not(windows))]
        for code in [128, 141, 255] {
            assert_eq!(
                CommandError::custom(code, "policy rejected")
                    .unwrap_err()
                    .code(),
                code
            );
        }
        #[cfg(windows)]
        assert_eq!(
            CommandError::custom(141, "policy rejected")
                .unwrap_err()
                .code(),
            141
        );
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
