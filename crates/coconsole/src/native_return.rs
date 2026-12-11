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

use coconsole_core::{error::CommandError, outcome::CommandOutcome};

use crate::command_output::CommandOutput;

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
}

impl PartialEq for PreservedNative {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Silent, Self::Silent) => true,
            (Self::Text(left), Self::Text(right)) => left == right,
            (Self::Status(left), Self::Status(right)) => left == right,
            (Self::Failure(left), Self::Failure(right)) => {
                left.kind() == right.kind() && left.message() == right.message()
            }
            _ => false,
        }
    }
}

impl PreservedNative {
    /// Text-mode outcome for this preserved value (06.08 termination,
    /// owned here): a non-empty text is written verbatim with exactly
    /// one trailing `\n` added only when missing; silent values write
    /// nothing; a status writes nothing and becomes the exit status.
    #[doc(hidden)]
    pub fn into_outcome(self) -> CommandOutcome<String> {
        match self {
            Self::Silent => CommandOutcome::Success(String::new()),
            Self::Text(text) => CommandOutcome::Success(terminate_once(text)),
            Self::Status(code) => CommandOutcome::ExplicitExit(code),
            Self::Failure(error) => CommandOutcome::Failure(error),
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

/// A native success value that can be preserved to the output layer.
///
/// Implemented by the facade for `()`, `String` and `ExitCode`. The
/// doc-hidden internal seam also lets a text-only custom type render
/// through preservation (see the `command_output` target); custom
/// values using the public `CommandOutput` trait (#18) normalize
/// through [`normalize_command_output`] instead.
#[doc(hidden)]
pub trait NativeValue {
    /// Preserves this value without stringification.
    fn preserved_value(self) -> PreservedNative;
}

/// A compatible handler return: a native value, or
/// `Result<T, CommandError>` where `T` is a native value. No other
/// error type is compatible (D27).
#[doc(hidden)]
pub trait NativeReturn {
    /// Preserves this return without stringification.
    fn preserved(self) -> PreservedNative;
}

impl<T: NativeValue> NativeReturn for T {
    fn preserved(self) -> PreservedNative {
        self.preserved_value()
    }
}

impl<V: NativeValue> NativeReturn for Result<V, CommandError> {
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
pub fn invoke_native<T: NativeReturn + 'static>(
    handler: impl FnOnce() -> Result<T, CommandError>,
) -> Result<Box<dyn Any>, CommandError> {
    handler().map(box_native_return)
}

/// Asynchronous counterpart of [`invoke_native`].
#[doc(hidden)]
pub async fn invoke_native_async<
    T: NativeReturn + 'static,
    F: Future<Output = Result<T, CommandError>>,
>(
    handler: impl FnOnce() -> F,
) -> Result<Box<dyn Any>, CommandError> {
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
