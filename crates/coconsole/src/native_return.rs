//! Typed native returns preserved to the output layer (06.08, #17;
//! 06.09, #18).
//!
//! Split out of `text_output` (the single output pipeline) without
//! changing the pipeline: this module is its normalization stage for
//! handler returns. A typed value is preserved by Rust type identity,
//! never stringified, and custom [`CommandOutput`] values normalize
//! through [`normalize_command_output`] at this same stage. The items
//! are re-exported through `text_output` so the doc-hidden
//! `__internal` generated-code paths are unchanged.

use std::{
    any::{Any, TypeId},
    future::Future,
    process::ExitCode,
};

use crate::core_contracts::{error::CommandError, outcome::CommandOutcome};

use crate::command_output::CommandOutput;
use crate::text_output::OutputMode;

/// A typed handler value preserved to the output layer (06.08, #17).
///
/// Preservation is by Rust type identity, never by stringification: a
/// successful `ExitCode` stays a status, a `String` stays verbatim
/// text (termination is the text rendering stage's policy, applied by
/// [`PreservedNative::into_outcome`]), and `()` and an empty `String`
/// stay silent. This is the internal seam the generated adapters
/// compile-check against; the public `CommandOutput` trait (#18)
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
    /// (#18/#20): the text rendering and, when the type is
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

/// Binary reduction of a native `ExitCode` return (06.14, D25):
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
    /// Text-mode outcome for this preserved value (06.08 termination,
    /// owned here; 06.14 binary `ExitCode` reduction, D25): a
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
                CommandOutcome::Failure(crate::secret::replace_secret_failure(error))
            }
            Self::Custom { text, .. } => match text {
                Some(text) => CommandOutcome::Success(terminate_once(text)),
                None => CommandOutcome::Success(String::new()),
            },
        }
    }

    /// Machine-mode outcome for this preserved value (06.11, SPEC-17
    /// truth table; 06.14 binary `ExitCode` reduction, D25 — the same
    /// reduction as the text path): `()`/`ExitCode` emit no machine payload, a native
    /// `String` is verbatim, and a JSON-capable custom value emits its
    /// JSON payload. Payloads are terminated exactly once (added only
    /// when missing) — the final framing ratified by the maintainer
    /// via the stage coordinator on 2026-12-11 (06.13, #23), with the
    /// ADR-28 error document (#22) as the failure-side framing;
    /// ADR-28 remains Proposed and its acceptance is a maintainer
    /// merge-time act. Help/version display text never reaches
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
                CommandOutcome::Failure(crate::secret::replace_secret_failure(error))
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
/// path (#18 / 06.09): borrows the typed value for its text payload,
/// terminates that payload once (`None` stays silent), and yields the
/// same core outcome native returns normalize to, so rendering still
/// goes through the single pipeline below — never a parallel path.
///
/// This is the seam typed-preservation work (#17) rebases onto: it is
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

/// Preservation stage for a custom [`CommandOutput`] value (#18/#20):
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
/// machine mode (D16): a general failure (exit 1).
fn text_only_output_rejection() -> CommandError {
    CommandError::general("custom output has no JSON capability for machine mode")
}

/// Single machine-capability authority for handler returns (#20):
/// whether a return type may be selected in machine mode, consultable
/// on the type before any handler runs. Custom types delegate to
/// their public [`CommandOutput::JSON_CAPABLE`] declaration — the
/// same constant payload capture reads, so guard and capture can
/// never diverge — while the native shapes (`()`, `String`,
/// `ExitCode`) are always capable (silent or verbatim per the truth
/// table). This is what lets the generated adapter reject a
/// text-only return in machine mode pre-handler.
#[doc(hidden)]
pub trait MachineCapable {
    /// Whether machine mode may select this return type.
    const JSON_CAPABLE: bool;
}

impl<T: CommandOutput> MachineCapable for T {
    const JSON_CAPABLE: bool = <T as CommandOutput>::JSON_CAPABLE;
}

impl MachineCapable for () {
    const JSON_CAPABLE: bool = true;
}

impl MachineCapable for String {
    const JSON_CAPABLE: bool = true;
}

impl MachineCapable for ExitCode {
    const JSON_CAPABLE: bool = true;
}

impl<V: MachineCapable> MachineCapable for Result<V, CommandError> {
    const JSON_CAPABLE: bool = <V as MachineCapable>::JSON_CAPABLE;
}

/// A native success value that can be preserved to the output layer.
///
/// Implemented by the facade for `()`, `String` and `ExitCode`. The
/// doc-hidden internal seam also lets a text-only custom type render
/// through preservation (see the `command_output` target); custom
/// values using the public `CommandOutput` trait (#18) normalize
/// through [`normalize_command_output`] instead.
#[doc(hidden)]
pub trait NativeValue {
    /// Whether this value carries a typed secret (#26): the internal
    /// detection marker the pipeline reads at normalization, before
    /// any rendering is captured. `Secret<T>` sets it; a custom
    /// output type carrying a `Secret` declares it on its own manual
    /// `NativeValue` implementation. Unmarked wrappers that leak a
    /// secret through their own rendering are the documented bypass
    /// (see `Secret`).
    const CONTAINS_SECRET: bool = false;

    /// Preserves this value without stringification.
    fn preserved_value(self) -> PreservedNative;
}

/// A compatible handler return: a native value, or
/// `Result<T, CommandError>` where `T` is a native value. No other
/// error type is compatible (D27).
#[doc(hidden)]
pub trait NativeReturn {
    /// Whether this return carries a typed secret (#26), propagated
    /// from the success value's [`NativeValue::CONTAINS_SECRET`].
    const CONTAINS_SECRET: bool;

    /// Preserves this return without stringification.
    fn preserved(self) -> PreservedNative;
}

impl<T: NativeValue> NativeReturn for T {
    const CONTAINS_SECRET: bool = T::CONTAINS_SECRET;

    fn preserved(self) -> PreservedNative {
        self.preserved_value()
    }
}

impl<V: NativeValue> NativeReturn for Result<V, CommandError> {
    const CONTAINS_SECRET: bool = V::CONTAINS_SECRET;

    fn preserved(self) -> PreservedNative {
        match self {
            Ok(value) => value.preserved_value(),
            Err(error) => PreservedNative::Failure(error),
        }
    }
}

impl NativeValue for () {
    fn preserved_value(self) -> PreservedNative {
        PreservedNative::Silent
    }
}

impl NativeValue for String {
    fn preserved_value(self) -> PreservedNative {
        // An empty String writes nothing in text mode, like ().
        if self.is_empty() {
            PreservedNative::Silent
        } else {
            PreservedNative::Text(self)
        }
    }
}

impl NativeValue for ExitCode {
    fn preserved_value(self) -> PreservedNative {
        PreservedNative::Status(self)
    }
}

/// Preserves an erased native return to its typed form by Rust
/// identity, without comparing source spellings. A type alias
/// behaves exactly like its underlying type. Unsupported erased
/// shapes preserve as the classified unsupported-return failure.
#[doc(hidden)]
pub fn preserve_erased_native_return(value: Box<dyn Any>) -> PreservedNative {
    if value.as_ref().type_id() == TypeId::of::<PreservedNative>() {
        return match value.downcast::<PreservedNative>() {
            Ok(preserved) => *preserved,
            Err(_) => PreservedNative::Failure(unsupported_return()),
        };
    }
    match native_return_preserver(value.as_ref().type_id()) {
        Some(preserve) => preserve(value),
        None => PreservedNative::Failure(unsupported_return()),
    }
}

/// Normalizes native return types by their Rust identity without comparing
/// source spellings. A type alias behaves exactly like its underlying type.
///
/// Compatibility shim over [`preserve_erased_native_return`] for the
/// existing text pipeline and generated-code callers; new typed
/// preservation goes through the preserved seam above.
#[doc(hidden)]
pub fn normalize_native_return(value: Box<dyn Any>) -> CommandOutcome<String> {
    preserve_erased_native_return(value).into_outcome()
}

/// Invokes a generated handler closure under the compile-time bound.
///
/// `T` must implement the internal [`NativeReturn`] seam, so an
/// unsupported handler return is rejected at compile time at the
/// generated adapter. The compatible shapes are `()`, `String`,
/// `ExitCode`, `Result<T, CommandError>` of those, and any user type
/// implementing the internal [`NativeValue`] seam; custom values
/// using the public `CommandOutput` trait (#18) normalize through
/// [`normalize_command_output`] at the same stage. Native returns
/// keep boxing raw (the Stage 05 erasure chain tests pin); a custom
/// seam type boxes its preserved form so the erased pipeline can
/// render it without knowing the concrete type.
#[doc(hidden)]
pub fn invoke_native<T: NativeReturn + MachineCapable + 'static>(
    handler: impl FnOnce() -> Result<T, CommandError>,
) -> Result<Box<dyn Any>, CommandError> {
    invoke_native_with_mode(OutputMode::Text, handler)
}

/// Like [`invoke_native`], but for an invocation whose resolved mode
/// is machine (#20): a return type without JSON capability is rejected
/// before the handler closure is evaluated, so the handler never runs
/// (D16). The capability is the return type's associated constant,
/// consultable without an instance. A secret-carrying return (#26) is
/// exempt from this pre-handler rejection: its handler runs and the
/// invocation fails at normalization with the fixed secret message.
#[doc(hidden)]
pub fn invoke_native_with_mode<T: NativeReturn + MachineCapable + 'static>(
    mode: OutputMode,
    handler: impl FnOnce() -> Result<T, CommandError>,
) -> Result<Box<dyn Any>, CommandError> {
    // A secret-carrying return is exempt (#26): it is not rejected
    // pre-handler for lacking JSON capability, so detection stays at
    // normalization with the one fixed secret message in both modes.
    if mode.is_machine() && !<T as MachineCapable>::JSON_CAPABLE && !T::CONTAINS_SECRET {
        return Err(text_only_output_rejection());
    }
    handler().map(box_native_return)
}

/// Asynchronous counterpart of [`invoke_native`].
#[doc(hidden)]
pub async fn invoke_native_async<
    T: NativeReturn + MachineCapable + 'static,
    F: Future<Output = Result<T, CommandError>>,
>(
    handler: impl FnOnce() -> F,
) -> Result<Box<dyn Any>, CommandError> {
    invoke_native_async_with_mode(OutputMode::Text, handler).await
}

/// Asynchronous counterpart of [`invoke_native_with_mode`]; the guard
/// runs before the handler closure evaluates, so an async text-only
/// return in machine mode never constructs the handler future. As in
/// the synchronous form, a secret-carrying return (#26) is exempt and
/// fails at normalization with the fixed secret message.
#[doc(hidden)]
pub async fn invoke_native_async_with_mode<
    T: NativeReturn + MachineCapable + 'static,
    F: Future<Output = Result<T, CommandError>>,
>(
    mode: OutputMode,
    handler: impl FnOnce() -> F,
) -> Result<Box<dyn Any>, CommandError> {
    if mode.is_machine() && !<T as MachineCapable>::JSON_CAPABLE && !T::CONTAINS_SECRET {
        return Err(text_only_output_rejection());
    }
    handler().await.map(box_native_return)
}

/// Runtime guard for erased registrations that bypass the generated
/// compile-checked adapters: rejects unsupported types by identity
/// before evaluating the handler closure, so the handler never runs.
#[doc(hidden)]
pub fn invoke_native_erased<T: 'static>(
    handler: impl FnOnce() -> Result<T, CommandError>,
) -> Result<Box<dyn Any>, CommandError> {
    if native_return_preserver(TypeId::of::<T>()).is_none() {
        return Err(unsupported_return());
    }
    handler().map(|value| Box::new(value) as Box<dyn Any>)
}

/// Asynchronous counterpart of [`invoke_native_erased`]; it rejects
/// unsupported types before evaluating the handler future, so an
/// unsupported async return type never constructs dependencies or
/// polled handler work.
#[doc(hidden)]
pub async fn invoke_native_async_erased<T: 'static, F: Future<Output = Result<T, CommandError>>>(
    handler: impl FnOnce() -> F,
) -> Result<Box<dyn Any>, CommandError> {
    if native_return_preserver(TypeId::of::<T>()).is_none() {
        return Err(unsupported_return());
    }
    handler().await.map(|value| Box::new(value) as Box<dyn Any>)
}

fn box_native_return<T: NativeReturn + 'static>(value: T) -> Box<dyn Any> {
    // Typed-secret boundary (#26, D23): only the success form is
    // replaced by the fixed secret failure, here at normalization and
    // before any rendering is written. A genuine `Err` from a
    // `Result<Secret<_>, CommandError>` return keeps its own failure
    // (kind, message, exit code) so source-chain replacement downstream
    // can still inspect it.
    if T::CONTAINS_SECRET {
        return match value.preserved() {
            PreservedNative::Failure(error) => {
                Box::new(PreservedNative::Failure(error)) as Box<dyn Any>
            }
            _ => {
                Box::new(PreservedNative::Failure(crate::secret::secret_failure())) as Box<dyn Any>
            }
        };
    }
    if native_return_preserver(TypeId::of::<T>()).is_some() {
        Box::new(value) as Box<dyn Any>
    } else {
        Box::new(value.preserved()) as Box<dyn Any>
    }
}

type NativeReturnPreserver = fn(Box<dyn Any>) -> PreservedNative;

fn native_return_preserver(id: TypeId) -> Option<NativeReturnPreserver> {
    [
        preserver_for::<()>(),
        preserver_for::<String>(),
        preserver_for::<ExitCode>(),
        preserver_for::<Result<(), CommandError>>(),
        preserver_for::<Result<String, CommandError>>(),
        preserver_for::<Result<ExitCode, CommandError>>(),
    ]
    .into_iter()
    .find_map(|(candidate, preserve)| (candidate == id).then_some(preserve))
}

fn preserver_for<T: NativeReturn + 'static>() -> (TypeId, NativeReturnPreserver) {
    (TypeId::of::<T>(), |value| match value.downcast::<T>() {
        Ok(value) => value.preserved(),
        Err(_) => PreservedNative::Failure(unsupported_return()),
    })
}

fn unsupported_return() -> CommandError {
    CommandError::general(
        "unsupported handler return; use (), String, ExitCode or Result of one of those types with CommandError",
    )
}
