//! Typed native values preserved by Rust type identity, and their
//! normalization into command outcomes.

use std::process::ExitCode;

use crate::commands::command_output::CommandOutput;
use crate::core_contracts::error::CommandError;
use crate::core_contracts::outcome::CommandOutcome;

/// A typed handler value preserved to the output layer.
///
/// Preservation is by Rust type identity, never by stringification: a
/// successful `ExitCode` stays a status, a `String` stays verbatim
/// text (termination is the text rendering stage's policy, applied by
/// [`PreservedNative::into_outcome`]), and `()` and an empty `String`
/// stay silent. This is the internal seam the generated adapters
/// compile-check against; the public `CommandOutput` trait
/// normalizes custom values through [`normalize_command_output`].
#[doc(hidden)]
#[derive(Debug)]
pub enum PreservedNative {
    /// Nothing to write: `()` or an empty `String`.
    Silent,
    /// Successful text, verbatim and unterminated at this stage.
    Text(String),
    /// An explicit process status from an `ExitCode` return.
    Status(ExitCode),
    /// A classified failure.
    Failure(CommandError),
    /// A custom [`CommandOutput`] payload preserved unstringified
    /// The text rendering and, when the type is
    /// JSON-capable, its serialized JSON payload, captured at the
    /// normalization stage before any stream write.
    Custom {
        /// Text payload, or `None` for a silent text rendering.
        text: Option<String>,
        /// Serialized JSON payload for a JSON-capable type, else `None`.
        json: Option<String>,
    },
}

impl PartialEq for PreservedNative {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Silent, Self::Silent) => true,
            (Self::Text(left), Self::Text(right)) => left == right,
            (Self::Status(left), Self::Status(right)) => left == right,
            (Self::Custom { text: lt, json: lj }, Self::Custom { text: rt, json: rj }) => {
                lt == rt && lj == rj
            }
            (Self::Failure(left), Self::Failure(right)) => {
                left.kind() == right.kind() && left.message() == right.message()
            }
            _ => false,
        }
    }
}

/// Binary reduction of a native `ExitCode` return:
/// `SUCCESS` stays success and every non-zero code becomes general
/// failure. Specific codes are lost by design; classified failures
/// are unaffected — a validated `CommandError::custom` keeps its
/// code and `invalid_usage` keeps `2`.
pub(crate) fn binary_exit_code(code: ExitCode) -> ExitCode {
    if code == ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

impl PreservedNative {
    /// Text-mode outcome for this preserved value (termination,
    /// owned here; binary `ExitCode` reduction): a
    /// non-empty text is written verbatim with exactly one trailing
    /// `\n` added only when missing; silent values write nothing; a
    /// status writes nothing and becomes the binary exit status.
    #[doc(hidden)]
    pub fn into_outcome(self) -> CommandOutcome<String> {
        match self {
            Self::Silent => CommandOutcome::Success(String::new()),
            Self::Text(text) => CommandOutcome::Success(terminate_once(text)),
            Self::Status(code) => CommandOutcome::ExplicitExit(binary_exit_code(code)),
            Self::Failure(error) => {
                CommandOutcome::Failure(crate::input::secret::replace_secret_failure(error))
            }
            Self::Custom { text, .. } => match text {
                Some(text) => CommandOutcome::Success(terminate_once(text)),
                None => CommandOutcome::Success(String::new()),
            },
        }
    }

    /// Machine-mode outcome for this preserved value (the same binary
    /// `ExitCode` reduction as the text path): `()`/`ExitCode` emit no machine payload, a native
    /// `String` is verbatim, and a JSON-capable custom value emits its
    /// JSON payload. Payloads are terminated exactly once (added only
    /// when missing). Help/version display text never reaches
    /// this stage.
    /// A text-only custom payload that somehow reaches rendering
    /// (the generated-adapter guard normally rejects it before the
    /// handler runs) fails as a general failure instead of leaking
    /// text into a machine stream.
    #[doc(hidden)]
    pub fn into_machine_outcome(self) -> CommandOutcome<String> {
        match self {
            Self::Silent => CommandOutcome::Success(String::new()),
            Self::Text(text) => CommandOutcome::Success(terminate_once(text)),
            Self::Status(code) => CommandOutcome::ExplicitExit(binary_exit_code(code)),
            Self::Failure(error) => {
                CommandOutcome::Failure(crate::input::secret::replace_secret_failure(error))
            }
            Self::Custom { text, json } => match json {
                Some(json) => CommandOutcome::Success(terminate_once(json)),
                None if text.is_none() => CommandOutcome::Success(String::new()),
                None => CommandOutcome::Failure(text_only_output_rejection()),
            },
        }
    }
}

/// Terminates native/custom text payloads exactly once: one trailing
/// `\n` is added when missing, an existing terminator is never doubled,
/// and an empty payload stays empty (silent, like `()`).
fn terminate_once(mut text: String) -> String {
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// Normalization stage for a custom [`CommandOutput`] value on the text
/// path: borrows the typed value for its text payload,
/// terminates that payload once (`None` stays silent), and yields the
/// same core outcome native returns normalize to, so rendering still
/// goes through the single pipeline below — never a parallel path.
///
/// This is the seam typed-preservation work rebases onto: it is
/// the text-path normalization of a `CommandOutput` value, while JSON
/// preservation of the typed value itself attaches at this same stage
/// before any stringification.
#[doc(hidden)]
pub fn normalize_command_output<T: CommandOutput>(value: T) -> CommandOutcome<String> {
    match value.render_text() {
        Some(text) => CommandOutcome::Success(terminate_once(text)),
        None => CommandOutcome::Success(String::new()),
    }
}

/// Preservation stage for a custom [`CommandOutput`] value:
/// captures both renderings unstringified — the text payload and, only
/// when the type declares JSON capability, its serialized JSON payload
/// — so the single pipeline can select per resolved mode at rendering
/// time. Gating capture on the capability constant means a text-only
/// type contributes no JSON payload even if its `render_json` were
/// overridden inconsistently.
#[doc(hidden)]
pub fn normalize_command_output_preserved<T: CommandOutput>(value: T) -> PreservedNative {
    let json = if T::JSON_CAPABLE {
        value.render_json()
    } else {
        None
    };
    let text = value.render_text();
    PreservedNative::Custom { text, json }
}

/// The classified rejection for a text-only custom output selected in
/// machine mode: a general failure (exit 1).
pub(super) fn text_only_output_rejection() -> CommandError {
    CommandError::general("custom output has no JSON capability for machine mode")
}
