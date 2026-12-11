//! Native text outcomes and the portable process exit boundary.
//!
//! Every framework text write runs through the single output pipeline in
//! this module (#10 / 06.02): normalization of the dispatch result, then
//! rendering and stream write with secondary-failure reporting, then the
//! process status those stages decide. There is no second rendering
//! path: the process entry point and the in-process captured entry
//! point share every stage and differ only in sink binding and in how a
//! write failure at the boundary surfaces.
//!
//! Typed native values reach the normalization stage preserved
//! (06.08, #17) as a [`PreservedNative`]: a non-`String` success such as
//! an `ExitCode` arrives as a status, never stringified. The
//! doc-hidden `__internal` `NativeValue`/`NativeReturn` seam is the
//! compile-time bound generated adapters check against; it is not the
//! public `CommandOutput` trait (#18), whose values normalize through
//! [`normalize_command_output`] at this same stage. The typed-secret
//! redaction boundary (06.16) attaches at
//! the same normalization stage, before any stream write.

use std::{
    any::{Any, TypeId},
    future::Future,
    io::{self, Write},
    process::ExitCode,
};

use coconsole_core::{
    error::CommandError,
    lifecycle::{LifecyclePhase, SecondaryFailure},
    outcome::CommandOutcome,
};

use crate::command_output::CommandOutput;
use crate::console::MessageLevel;
use crate::execution::SyncOutcome;

/// Output mode selected for one invocation at the execution boundary
/// (SPEC-16, #20): text unless a layer selects machine.
///
/// Resolution precedence, highest first: the command layer
/// (`#[command(machine = false)]`), then per-call `OutputMode`, then
/// the global `--json` flag, then the text default. The type's
/// default is [`Text`](OutputMode::Text); absence of a
/// per-call layer is not `Text` — the existing entry points pass no
/// layer at all, so the `--json` flag still decides on those paths,
/// while an explicit sibling call with `Text` overrides the flag back
/// to text and `Machine` selects machine mode without any flag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OutputMode {
    /// Human-readable text output (the default).
    #[default]
    Text,
    /// Machine-readable output: success payloads follow the
    /// return-shape truth table in SPEC-17 (no payload for
    /// `()`/`ExitCode`, verbatim native `String`, JSON payload for a
    /// JSON-capable custom [`CommandOutput`]).
    Machine,
}

impl OutputMode {
    /// Whether this mode selects the machine stage of the pipeline.
    pub fn is_machine(self) -> bool {
        matches!(self, Self::Machine)
    }
}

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
            Self::Custom { text, .. } => match text {
                Some(text) => CommandOutcome::Success(terminate_once(text)),
                None => CommandOutcome::Success(String::new()),
            },
        }
    }

    /// Machine-mode outcome for this preserved value (06.11, SPEC-17
    /// truth table): `()`/`ExitCode` emit no machine payload, a native
    /// `String` is verbatim, and a JSON-capable custom value emits its
    /// JSON payload. Payloads are terminated once (added only when
    /// missing) as interim framing pending ADR-15 machine framing
    /// (#22); help/version display text never reaches this stage.
    /// A text-only custom payload that somehow reaches rendering
    /// (the generated-adapter guard normally rejects it before the
    /// handler runs) fails as a general failure instead of leaking
    /// text into a machine stream.
    #[doc(hidden)]
    pub fn into_machine_outcome(self) -> CommandOutcome<String> {
        match self {
            Self::Silent => CommandOutcome::Success(String::new()),
            Self::Text(text) => CommandOutcome::Success(terminate_once(text)),
            Self::Status(code) => CommandOutcome::ExplicitExit(code),
            Self::Failure(error) => CommandOutcome::Failure(error),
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

/// A native success value that can be preserved to the output layer.
///
/// Implemented by the facade for `()`, `String` and `ExitCode`. The
/// doc-hidden internal seam also lets a text-only custom type render
/// through preservation (see the `command_output` target); custom
/// values using the public `CommandOutput` trait (#18) normalize
/// through [`normalize_command_output`] instead.
#[doc(hidden)]
pub trait NativeValue {
    /// Whether this value may be selected in machine mode (#20): the
    /// native shapes (`()`, `String`, `ExitCode`) are always capable —
    /// silent or verbatim per the truth table — while a custom type
    /// defaults to text-only and must opt in, mirroring its
    /// [`CommandOutput::JSON_CAPABLE`] declaration. Consultable on the
    /// type before any handler runs, which is what lets the generated
    /// adapter reject a text-only return in machine mode pre-handler.
    const JSON_CAPABLE: bool = false;

    /// Preserves this value without stringification.
    fn preserved_value(self) -> PreservedNative;
}

/// A compatible handler return: a native value, or
/// `Result<T, CommandError>` where `T` is a native value. No other
/// error type is compatible (D27).
#[doc(hidden)]
pub trait NativeReturn {
    /// Machine-mode capability of the success value (see
    /// [`NativeValue::JSON_CAPABLE`]); an `Err` arm changes nothing.
    const JSON_CAPABLE: bool;

    /// Preserves this return without stringification.
    fn preserved(self) -> PreservedNative;
}

impl<T: NativeValue> NativeReturn for T {
    const JSON_CAPABLE: bool = T::JSON_CAPABLE;

    fn preserved(self) -> PreservedNative {
        self.preserved_value()
    }
}

impl<V: NativeValue> NativeReturn for Result<V, CommandError> {
    const JSON_CAPABLE: bool = V::JSON_CAPABLE;

    fn preserved(self) -> PreservedNative {
        match self {
            Ok(value) => value.preserved_value(),
            Err(error) => PreservedNative::Failure(error),
        }
    }
}

impl NativeValue for () {
    const JSON_CAPABLE: bool = true;

    fn preserved_value(self) -> PreservedNative {
        PreservedNative::Silent
    }
}

impl NativeValue for String {
    const JSON_CAPABLE: bool = true;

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
    const JSON_CAPABLE: bool = true;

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
    invoke_native_with_mode(OutputMode::Text, handler)
}

/// Like [`invoke_native`], but for an invocation whose resolved mode
/// is machine (#20): a return type without JSON capability is rejected
/// before the handler closure is evaluated, so the handler never runs
/// (D16). The capability is the return type's associated constant,
/// consultable without an instance.
#[doc(hidden)]
pub fn invoke_native_with_mode<T: NativeReturn + 'static>(
    mode: OutputMode,
    handler: impl FnOnce() -> Result<T, CommandError>,
) -> Result<Box<dyn Any>, CommandError> {
    if mode.is_machine() && !T::JSON_CAPABLE {
        return Err(text_only_output_rejection());
    }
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
    invoke_native_async_with_mode(OutputMode::Text, handler).await
}

/// Asynchronous counterpart of [`invoke_native_with_mode`]; the guard
/// runs before the handler closure evaluates, so an async text-only
/// return in machine mode never constructs the handler future.
#[doc(hidden)]
pub async fn invoke_native_async_with_mode<
    T: NativeReturn + 'static,
    F: Future<Output = Result<T, CommandError>>,
>(
    mode: OutputMode,
    handler: impl FnOnce() -> F,
) -> Result<Box<dyn Any>, CommandError> {
    if mode.is_machine() && !T::JSON_CAPABLE {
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

/// Writes a native outcome to the appropriate stream and chooses its process
/// status. Write failures propagate; no formatting or machine envelope is
/// added here. Native `String` returns arrive already newline-terminated
/// by normalization (see [`PreservedNative::into_outcome`]); display text
/// (help/version) is written verbatim.
///
/// This is the generated-code (`__internal`) entry into the pipeline's
/// rendering stage for an already-normalized outcome, with no secondary
/// failures. It delegates to the same rendering body the pipeline uses;
/// it is not a parallel path.
#[doc(hidden)]
pub fn render_text(
    result: CommandOutcome<String>,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> io::Result<ExitCode> {
    render_text_with_secondary(result, &[], stdout, stderr)
}

/// Returns a portable exit status for a classified error, rejecting
/// out-of-range custom statuses rather than truncating them.
fn portable_exit_code(code: u16) -> io::Result<ExitCode> {
    // Portable exit status (SPEC-17).
    let code = u8::try_from(code).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("unrepresentable portable exit status: {code}"),
        )
    })?;
    Ok(ExitCode::from(code))
}

/// Lowercase label naming the phase a secondary failure came from.
fn phase_label(phase: LifecyclePhase) -> &'static str {
    match phase {
        LifecyclePhase::Before => "before",
        LifecyclePhase::Handler => "handler",
        LifecyclePhase::After => "after",
        LifecyclePhase::Finally => "finally",
    }
}

/// Writes `text` to a diagnostics sink with exactly one trailing
/// `\n`: added when missing, never doubled when present, so an empty
/// text is a single blank line and interior bytes pass unchanged.
///
/// This is the message-termination policy (06.05); it belongs to the
/// pipeline so `Console` messages and the pipeline's own primary and
/// secondary diagnostics terminate identically. It does not cover
/// native returns, whose termination is a separate policy (06.08).
fn write_terminated_message(stderr: &mut impl Write, text: &str) -> io::Result<()> {
    stderr.write_all(text.as_bytes())?;
    if !text.ends_with('\n') {
        stderr.write_all(b"\n")?;
    }
    Ok(())
}

/// SGR color prefix per message level (06.07, #16): the styling
/// the facade renderer adds when the stderr role is styled.
fn level_color(level: MessageLevel) -> &'static str {
    match level {
        MessageLevel::Info => "\x1b[36m",
        MessageLevel::Warning => "\x1b[33m",
        MessageLevel::Error => "\x1b[31m",
    }
}

/// Routes one text message by level and writes it, terminated once,
/// to the diagnostics sink (06.05, SPEC-16 routing table).
///
/// In text mode every level is a diagnostic, so info, warning and
/// error all land on stderr, whatever the invocation result; the
/// primary-results sink is never touched. Machine-mode disposition
/// (folding into the versioned error document) is recorded in the
/// SPEC-16 table and implemented with 06.13, alongside the mode API
/// that selects it — the facade-local `Machine` styling choice
/// (06.07) already guarantees no ANSI is emitted on this path.
///
/// When `styled` is set (the facade's D34 decision for the stderr
/// role), the text is wrapped in the level color and reset before
/// the single terminator; an empty (or newline-only) message stays
/// a plain blank line, with no escape codes around nothing.
pub(crate) fn write_text_message(
    stderr: &mut impl Write,
    level: MessageLevel,
    text: &str,
    styled: bool,
) -> io::Result<()> {
    if styled {
        let core = text.strip_suffix('\n').unwrap_or(text);
        // A core of only line breaks styles nothing: no escape
        // codes around blank lines (covers "\n\n", "\r\n", ...).
        if !core.chars().all(|c| c == '\n' || c == '\r') {
            stderr.write_all(level_color(level).as_bytes())?;
            stderr.write_all(core.as_bytes())?;
            stderr.write_all(b"\x1b[0m")?;
            return stderr.write_all(b"\n");
        }
    }
    write_terminated_message(stderr, text)
}

/// Writes a native primary outcome plus any secondary after/finally
/// failures, and chooses the process status.
///
/// Precedence is deterministic: a primary failure keeps its message and
/// exit code. Every secondary failure then follows on stderr, one
/// `{phase} hook failure: {message}` line each, in the deterministic
/// order dispatch produced them (after failures in reverse registration
/// order, then finally failures in reverse registration order). When
/// the primary outcome is not a failure (success or explicit exit) but
/// secondaries exist, the first secondary fixes the process status. An
/// out-of-range primary code is rejected only after every secondary has
/// been reported, never before.
pub(crate) fn render_text_with_secondary(
    result: CommandOutcome<String>,
    secondary: &[SecondaryFailure],
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> io::Result<ExitCode> {
    // Secondary-failure precedence (#209, SPEC-15/SPEC-17).
    let primary_is_failure = matches!(result, CommandOutcome::Failure(_));
    // Retain the conversion result until after secondary reporting: an
    // out-of-range primary code must still reject, but only after every
    // secondary failure has been reported on stderr.
    let mut code = match result {
        CommandOutcome::Success(text) => {
            stdout.write_all(text.as_bytes())?;
            Ok(ExitCode::SUCCESS)
        }
        CommandOutcome::ExplicitExit(code) => Ok(code),
        CommandOutcome::Failure(error) => {
            write_terminated_message(stderr, error.message())?;
            portable_exit_code(error.exit_code())
        }
    };
    for failure in secondary {
        let line = format!(
            "{} hook failure: {}",
            phase_label(failure.phase()),
            failure.error().message()
        );
        write_terminated_message(stderr, &line)?;
    }
    if !primary_is_failure && let Some(first) = secondary.first() {
        code = portable_exit_code(first.error().exit_code());
    }
    code
}

/// Normalization stage of the single output pipeline (#10 / 06.02): maps
/// the dispatch result to the core outcome. Display text is already
/// formatted and passes verbatim; a returned native value is normalized
/// by type identity; an `Err` is already classified. This is the sole
/// conversion site — the process and captured entry points below share
/// it, so their rendering cannot diverge. Typed native values are
/// preserved here before this conversion (06.08); the typed-secret
/// redaction boundary (06.16) attaches at the same stage, before any
/// stream write.
fn normalize_sync_outcome(
    result: Result<SyncOutcome, CommandError>,
    mode: OutputMode,
) -> CommandOutcome<String> {
    match result {
        // Display text (help/version) is the recorded exception: it
        // stays display text on stdout under every mode (D17) and
        // never reaches machine normalization.
        Ok(SyncOutcome::Display(text)) => CommandOutcome::Success(text),
        Ok(SyncOutcome::Returned(value)) => {
            let preserved = preserve_erased_native_return(value);
            match mode {
                OutputMode::Text => preserved.into_outcome(),
                OutputMode::Machine => preserved.into_machine_outcome(),
            }
        }
        Err(error) => CommandOutcome::Failure(error),
    }
}

/// The single output pipeline (#10 / 06.02): normalization first, then
/// rendering and stream write (including secondary-failure reporting),
/// yielding the process status those stages decide. Entry points differ
/// only in sink binding and in how an `io` failure at this boundary is
/// surfaced; no other code renders a native outcome.
pub(crate) fn run_text_pipeline(
    result: Result<SyncOutcome, CommandError>,
    secondary: &[SecondaryFailure],
    mode: OutputMode,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> io::Result<ExitCode> {
    render_text_with_secondary(
        normalize_sync_outcome(result, mode),
        secondary,
        stdout,
        stderr,
    )
}

/// Applies the process result policy including secondary after/finally
/// failures: the primary outcome is rendered first, secondaries follow
/// on stderr in deterministic order, and the exit status follows the
/// secondary-failure precedence rule (see [`render_text_with_secondary`]).
pub(crate) fn write_process_result_full(
    result: Result<SyncOutcome, CommandError>,
    secondary: &[SecondaryFailure],
    mode: OutputMode,
) -> ExitCode {
    // Secondary-failure precedence (#209).
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    match run_text_pipeline(result, secondary, mode, &mut stdout, &mut stderr).and_then(|code| {
        stdout.flush()?;
        stderr.flush()?;
        Ok(code)
    }) {
        Ok(code) => code,
        Err(error) => {
            let _ = writeln!(stderr, "could not write command result: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Renders a process result into captured buffers instead of process
/// streams, for in-process execution.
pub(crate) fn render_captured(
    result: Result<SyncOutcome, CommandError>,
    secondary: &[SecondaryFailure],
    mode: OutputMode,
    stdout: &mut Vec<u8>,
    stderr: &mut Vec<u8>,
) -> ExitCode {
    match run_text_pipeline(result, secondary, mode, stdout, stderr) {
        Ok(code) => code,
        Err(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::SyncOutcome;

    #[test]
    fn write_process_result_full_returns_the_native_exit_code() {
        let returned = SyncOutcome::Returned(Box::new(ExitCode::from(3)) as Box<dyn Any>);
        assert_eq!(
            write_process_result_full(Ok(returned), &[], OutputMode::Text),
            ExitCode::from(3)
        );

        let shown = SyncOutcome::Display(String::new());
        assert_eq!(
            write_process_result_full(Ok(shown), &[], OutputMode::Text),
            ExitCode::SUCCESS
        );
    }

    fn secondary(phase: LifecyclePhase, error: CommandError) -> SecondaryFailure {
        SecondaryFailure::new(phase, error)
    }

    #[test]
    fn primary_failure_keeps_its_code_and_secondaries_follow_on_stderr() {
        let mut stdout: Vec<u8> = Vec::new();
        let mut stderr: Vec<u8> = Vec::new();
        let secondaries = [
            secondary(
                LifecyclePhase::After,
                CommandError::general("after hook boom"),
            ),
            secondary(
                LifecyclePhase::Finally,
                CommandError::custom(7, "finally boom"),
            ),
        ];
        let code = render_text_with_secondary(
            CommandOutcome::Failure(CommandError::invalid_usage("handler failed")),
            &secondaries,
            &mut stdout,
            &mut stderr,
        )
        .unwrap();
        assert_eq!(code, ExitCode::from(2));
        assert!(stdout.is_empty());
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            "handler failed\n\
             after hook failure: after hook boom\n\
             finally hook failure: finally boom\n"
        );
    }

    #[test]
    fn success_with_secondary_promotes_first_secondary_code() {
        let mut stdout: Vec<u8> = Vec::new();
        let mut stderr: Vec<u8> = Vec::new();
        let secondaries = [
            secondary(
                LifecyclePhase::After,
                CommandError::invalid_usage("after boom"),
            ),
            secondary(
                LifecyclePhase::Finally,
                CommandError::general("finally boom"),
            ),
        ];
        let code = render_text_with_secondary(
            CommandOutcome::Success("done\n".to_string()),
            &secondaries,
            &mut stdout,
            &mut stderr,
        )
        .unwrap();
        assert_eq!(code, ExitCode::from(2));
        assert_eq!(String::from_utf8(stdout).unwrap(), "done\n");
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            "after hook failure: after boom\nfinally hook failure: finally boom\n"
        );
    }

    #[test]
    fn explicit_exit_with_secondary_uses_first_secondary_code() {
        // Decided in #209 (S6): with no primary *failure*, the first
        // secondary fixes the process status, including over an explicit
        // exit status.
        let mut stdout: Vec<u8> = Vec::new();
        let mut stderr: Vec<u8> = Vec::new();
        let secondaries = [secondary(
            LifecyclePhase::Finally,
            CommandError::general("finally boom"),
        )];
        let code = render_text_with_secondary(
            CommandOutcome::ExplicitExit(ExitCode::from(7)),
            &secondaries,
            &mut stdout,
            &mut stderr,
        )
        .unwrap();
        assert_eq!(code, ExitCode::FAILURE);
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            "finally hook failure: finally boom\n"
        );
    }

    #[test]
    fn out_of_range_primary_still_reports_secondaries_before_error() {
        let mut stdout: Vec<u8> = Vec::new();
        let mut stderr: Vec<u8> = Vec::new();
        let secondaries = [secondary(
            LifecyclePhase::Finally,
            CommandError::general("finally boom"),
        )];
        let error = render_text_with_secondary(
            CommandOutcome::Failure(CommandError::custom(256, "before failed")),
            &secondaries,
            &mut stdout,
            &mut stderr,
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains("256"));
        assert!(stdout.is_empty());
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            "before failed\nfinally hook failure: finally boom\n"
        );
    }

    #[test]
    fn secondary_message_ending_in_newline_is_not_doubled() {
        let mut stdout: Vec<u8> = Vec::new();
        let mut stderr: Vec<u8> = Vec::new();
        let secondaries = [secondary(
            LifecyclePhase::Finally,
            CommandError::general("cleanup failed\n"),
        )];
        let code = render_text_with_secondary(
            CommandOutcome::Success(String::new()),
            &secondaries,
            &mut stdout,
            &mut stderr,
        )
        .unwrap();
        assert_eq!(code, ExitCode::FAILURE);
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            "finally hook failure: cleanup failed\n"
        );
    }

    #[test]
    fn pipeline_normalizes_display_returned_and_err_through_one_path() {
        // Display text is already formatted and passes verbatim.
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_text_pipeline(
            Ok(SyncOutcome::Display("help\n".to_string())),
            &[],
            OutputMode::Text,
            &mut out,
            &mut err,
        )
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(String::from_utf8(out).unwrap(), "help\n");
        assert!(err.is_empty());

        // A returned native String is normalized (terminated once) by the
        // same pipeline before any write.
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let returned = SyncOutcome::Returned(Box::new("value".to_string()) as Box<dyn Any>);
        let code =
            run_text_pipeline(Ok(returned), &[], OutputMode::Text, &mut out, &mut err).unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(String::from_utf8(out).unwrap(), "value\n");
        assert!(err.is_empty());

        // An unsupported returned type fails the invocation inside the
        // pipeline: nothing reaches stdout, the diagnostic uses stderr.
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let returned = SyncOutcome::Returned(Box::new(17_u16) as Box<dyn Any>);
        let code =
            run_text_pipeline(Ok(returned), &[], OutputMode::Text, &mut out, &mut err).unwrap();
        assert_eq!(code, ExitCode::FAILURE);
        assert!(out.is_empty());
        assert!(
            String::from_utf8(err)
                .unwrap()
                .contains("unsupported handler return")
        );

        // A classified Err keeps its message and portable status.
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_text_pipeline(
            Err(CommandError::invalid_usage("bad argument")),
            &[],
            OutputMode::Text,
            &mut out,
            &mut err,
        )
        .unwrap();
        assert_eq!(code, ExitCode::from(2));
        assert!(out.is_empty());
        assert_eq!(String::from_utf8(err).unwrap(), "bad argument\n");
    }

    #[test]
    fn text_messages_route_every_level_to_the_diagnostics_sink_terminated_once() {
        // The 06.05 routing table, text column: info, warning and
        // error are all diagnostics, so the helper writes each level
        // to the diagnostics sink it is handed, terminated exactly
        // once (added when missing, kept when present).
        for level in [
            MessageLevel::Info,
            MessageLevel::Warning,
            MessageLevel::Error,
        ] {
            let mut stderr: Vec<u8> = Vec::new();
            write_text_message(&mut stderr, level, "note", false).unwrap();
            assert_eq!(String::from_utf8(stderr).unwrap(), "note\n", "{level:?}");

            let mut stderr: Vec<u8> = Vec::new();
            write_text_message(&mut stderr, level, "note\n", false).unwrap();
            assert_eq!(String::from_utf8(stderr).unwrap(), "note\n", "{level:?}");
        }
    }

    #[test]
    fn styled_messages_wrap_the_level_color_and_reset_before_the_terminator() {
        for (level, prefix) in [
            (MessageLevel::Info, "\x1b[36m"),
            (MessageLevel::Warning, "\x1b[33m"),
            (MessageLevel::Error, "\x1b[31m"),
        ] {
            let mut stderr: Vec<u8> = Vec::new();
            write_text_message(&mut stderr, level, "note", true).unwrap();
            assert_eq!(
                String::from_utf8(stderr).unwrap(),
                format!("{prefix}note\x1b[0m\n"),
                "{level:?} unterminated"
            );

            // An already-terminated message keeps exactly one `\n`,
            // after the reset, never doubled.
            let mut stderr: Vec<u8> = Vec::new();
            write_text_message(&mut stderr, level, "note\n", true).unwrap();
            assert_eq!(
                String::from_utf8(stderr).unwrap(),
                format!("{prefix}note\x1b[0m\n"),
                "{level:?} terminated"
            );
        }
    }

    #[test]
    fn styled_empty_messages_emit_no_escape_codes() {
        // A blank line carries no styling: codes around nothing
        // would only risk leaking color state into the next line.
        // A core of only line breaks (any count, CR or LF) is
        // nothing to style and passes through plain, terminated
        // exactly as the unstyled path terminates it.
        for (text, expected) in [("", "\n"), ("\n", "\n"), ("\n\n", "\n\n"), ("\r\n", "\r\n")] {
            let mut stderr: Vec<u8> = Vec::new();
            write_text_message(&mut stderr, MessageLevel::Error, text, true).unwrap();
            assert_eq!(String::from_utf8(stderr).unwrap(), expected, "{text:?}");
        }
    }

    #[test]
    fn no_secondary_keeps_the_existing_rendering() {
        let mut stdout: Vec<u8> = Vec::new();
        let mut stderr: Vec<u8> = Vec::new();
        let code = render_text_with_secondary(
            CommandOutcome::ExplicitExit(ExitCode::from(7)),
            &[],
            &mut stdout,
            &mut stderr,
        )
        .unwrap();
        assert_eq!(code, ExitCode::from(7));
        assert!(stderr.is_empty());

        let code = render_text_with_secondary(
            CommandOutcome::Success("done\n".to_string()),
            &[],
            &mut stdout,
            &mut stderr,
        )
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(String::from_utf8(stdout).unwrap(), "done\n");
        assert!(stderr.is_empty());
    }

    #[test]
    fn machine_pipeline_truth_table_through_the_one_path() {
        // Display text (help/version) stays verbatim under machine mode.
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_text_pipeline(
            Ok(SyncOutcome::Display("help\n".to_string())),
            &[],
            OutputMode::Machine,
            &mut out,
            &mut err,
        )
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(String::from_utf8(out).unwrap(), "help\n");
        assert!(err.is_empty());

        // Native String verbatim; () and ExitCode emit no payload.
        for (value, expected_out, expected_code) in [
            (
                Box::new("value".to_string()) as Box<dyn Any>,
                "value\n",
                ExitCode::SUCCESS,
            ),
            (Box::new(()) as Box<dyn Any>, "", ExitCode::SUCCESS),
            (
                Box::new(ExitCode::from(7)) as Box<dyn Any>,
                "",
                ExitCode::from(7),
            ),
        ] {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let code = run_text_pipeline(
                Ok(SyncOutcome::Returned(value)),
                &[],
                OutputMode::Machine,
                &mut out,
                &mut err,
            )
            .unwrap();
            assert_eq!(code, expected_code);
            assert_eq!(String::from_utf8(out).unwrap(), expected_out);
            assert!(err.is_empty());
        }

        // A JSON-capable custom payload renders its JSON; a text-only
        // custom payload that reaches rendering (guard bypassed) fails
        // instead of leaking text.
        let custom = PreservedNative::Custom {
            text: Some("count: 3".to_string()),
            json: Some("{\"count\":3}".to_string()),
        };
        match custom.into_machine_outcome() {
            CommandOutcome::Success(text) => assert_eq!(text, "{\"count\":3}\n"),
            other => panic!("expected JSON success, got {other:?}"),
        }
        let slipped = PreservedNative::Custom {
            text: Some("count: 3".to_string()),
            json: None,
        };
        match slipped.into_machine_outcome() {
            CommandOutcome::Failure(error) => {
                assert!(error.message().contains("no JSON capability"));
                assert_eq!(error.exit_code(), 1);
            }
            other => panic!("expected capability failure, got {other:?}"),
        }
    }

    #[test]
    fn invoke_with_mode_rejects_text_only_before_the_handler_sync_and_async() {
        use std::cell::Cell;

        struct TextOnly;
        impl NativeValue for TextOnly {
            fn preserved_value(self) -> PreservedNative {
                PreservedNative::Text("words".to_string())
            }
        }

        let ran = Cell::new(false);
        let error = invoke_native_with_mode(OutputMode::Machine, || {
            ran.set(true);
            Ok::<TextOnly, CommandError>(TextOnly)
        })
        .expect_err("text-only return must be rejected in machine mode");
        assert!(!ran.get(), "handler closure must not evaluate");
        assert!(error.message().contains("no JSON capability"));

        // Text mode and capable native returns still run.
        let ran = Cell::new(false);
        invoke_native_with_mode(OutputMode::Text, || {
            ran.set(true);
            Ok::<TextOnly, CommandError>(TextOnly)
        })
        .expect("text mode runs a text-only return");
        assert!(ran.get());
        let boxed = invoke_native_with_mode(OutputMode::Machine, || {
            Ok::<String, CommandError>("value".to_string())
        })
        .expect("native String is machine-capable");
        assert_eq!(
            *boxed.downcast::<String>().expect("String boxes raw"),
            "value"
        );

        let ran = Cell::new(false);
        let error = coconsole_test_support::complete(invoke_native_async_with_mode(
            OutputMode::Machine,
            || {
                ran.set(true);
                async move { Ok::<TextOnly, CommandError>(TextOnly) }
            },
        ))
        .expect_err("async text-only return must be rejected in machine mode");
        assert!(!ran.get(), "async handler closure must not evaluate");
        assert!(error.message().contains("no JSON capability"));
    }
}
