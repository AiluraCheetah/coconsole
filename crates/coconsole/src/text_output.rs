//! Native text outcomes and the portable process exit boundary.
//!
//! Every framework text write runs through the single output pipeline in
//! this module (#10 / 06.02): normalization of the dispatch result, then
//! rendering and stream write with secondary-failure reporting, then the
//! process status those stages decide. There is no second rendering
//! path: the process entry point and the in-process captured entry
//! point share every stage and differ only in sink binding.
//!
//! A write or flush failure at the rendering stage is classified
//! per stream and failure class and mapped to a status here
//! (06.17, #27, D36/D37): an immediate stdout broken pipe — at
//! write or at flush — maps to 141, a partial stdout write and
//! every other stdout failure map to failure (1), each class with
//! its own diagnostic; a stderr failure is never retried and the
//! status already decided stands. Consumer writes through
//! `Console` keep propagating their `io` error to the handler
//! unchanged (06.03); only framework pipeline writes classify.
//!
//! Typed native values reach the normalization stage preserved
//! (06.08, #17) as a [`PreservedNative`]: a non-`String` success such as
//! an `ExitCode` arrives as a status, never stringified. The
//! doc-hidden `__internal` `NativeValue`/`NativeReturn` seam is the
//! compile-time bound generated adapters check against; it is not the
//! public `CommandOutput` trait (#18), whose values normalize through
//! [`normalize_command_output`] at this same stage. The typed-secret
//! redaction boundary (06.16, #26) sits at the same normalization
//! stage, before any stream write: a [`Secret`](crate::Secret) reaching
//! this stage fails the invocation instead of rendering.

use std::{
    io::{self, Write},
    process::ExitCode,
};

use coconsole_core::{
    error::CommandError,
    lifecycle::{LifecyclePhase, SecondaryFailure},
    outcome::CommandOutcome,
};

use crate::console::MessageLevel;
use crate::execution::SyncOutcome;
use crate::machine_error::{MachineDiagnostic, MachineErrorDocument};

pub use crate::native_return::{
    MachineCapable, NativeReturn, NativeValue, PreservedNative, invoke_native, invoke_native_async,
    invoke_native_async_erased, invoke_native_async_with_mode, invoke_native_erased,
    invoke_native_with_mode, normalize_command_output, normalize_command_output_preserved,
    normalize_native_return, preserve_erased_native_return,
};

/// Writes a native outcome to the appropriate stream and chooses its process
/// status. Write and flush failures are classified per stream and
/// failure class and mapped to a status (06.17, D36/D37) instead of
/// propagating: stdout failures report their class on stderr where
/// it accepts writes, and a stderr failure keeps the status already
/// decided without any retry. No formatting or machine envelope is
/// added here. Native `String` returns arrive already
/// newline-terminated by normalization (see
/// [`PreservedNative::into_outcome`]); display text (help/version)
/// is written verbatim.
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
) -> ExitCode {
    render_text_with_secondary(result, &[], stdout, stderr)
}

/// Returns the process status for a classified error's code.
///
/// Standard codes are `1`/`2` and custom codes are validated at
/// construction against the per-platform range (06.14, D24-D26),
/// so every code a `CommandError` can carry is representable as a
/// `u8`; no late rejection or collapse remains at rendering.
fn validated_exit_code(code: u16) -> ExitCode {
    ExitCode::from(u8::try_from(code).expect("error codes are validated at construction (06.14)"))
}

/// The framework stream a classified output failure came from.
#[derive(Clone, Copy, Debug, PartialEq)]
enum FailureStream {
    Stdout,
    Stderr,
}

impl FailureStream {
    fn label(self) -> &'static str {
        match self {
            Self::Stdout => "stdout",
            Self::Stderr => "stderr",
        }
    }
}

/// Whether the failure happened while writing bytes or while
/// flushing already-accepted bytes: distinct classes in the 06.17
/// matrix, with distinct diagnostics.
#[derive(Clone, Copy, Debug, PartialEq)]
enum FailureOperation {
    Write,
    Flush,
}

/// One framework write/flush failure, classified for the 06.17
/// matrix (D36/D37): the stream, the operation, how many bytes the
/// sink accepted before a write failed (`0` for an immediate or
/// flush failure), and the underlying error.
#[derive(Debug)]
struct OutputFailure {
    stream: FailureStream,
    operation: FailureOperation,
    accepted: usize,
    error: io::Error,
}

impl OutputFailure {
    /// The process status this failure fixes on the stdout role
    /// (D36): an immediate broken pipe — at write, before any byte
    /// was accepted, or at flush — maps to 141, the shell SIGPIPE
    /// convention; a partial write (bytes already accepted cannot
    /// be retracted, experiment 01-09) and every other failure map
    /// to general failure. Never consulted for stderr failures,
    /// where the status already decided stands (D37).
    fn status(&self) -> ExitCode {
        let broken_pipe = self.error.kind() == io::ErrorKind::BrokenPipe;
        let immediate = self.operation == FailureOperation::Flush || self.accepted == 0;
        if broken_pipe && immediate {
            ExitCode::from(141)
        } else {
            ExitCode::FAILURE
        }
    }

    /// The distinct diagnostic naming this class: one text line in
    /// text rendering, the same text folded into the machine
    /// document's diagnostics in machine rendering.
    fn diagnostic(&self) -> String {
        match self.operation {
            FailureOperation::Flush => {
                format!(
                    "could not flush command result to {}: {}",
                    self.stream.label(),
                    self.error
                )
            }
            FailureOperation::Write if self.accepted > 0 => {
                let unit = if self.accepted == 1 { "byte" } else { "bytes" };
                format!(
                    "could not write command result to {}: partial write after {} {}: {}",
                    self.stream.label(),
                    self.accepted,
                    unit,
                    self.error
                )
            }
            FailureOperation::Write => {
                format!(
                    "could not write command result to {}: {}",
                    self.stream.label(),
                    self.error
                )
            }
        }
    }
}

/// Writes all of `bytes` to one framework stream and flushes it, so
/// a returned write is a delivered write (the `Console` write
/// semantics). `Interrupted` retries in place, as `write_all`
/// does; a zero-byte accept is a write failure; any failure is
/// classified with the byte count accepted before it.
fn write_all_classified(
    stream: FailureStream,
    sink: &mut impl Write,
    bytes: &[u8],
) -> Result<(), OutputFailure> {
    let mut accepted = 0;
    let mut rest = bytes;
    while !rest.is_empty() {
        match sink.write(rest) {
            Ok(0) => {
                return Err(OutputFailure {
                    stream,
                    operation: FailureOperation::Write,
                    accepted,
                    error: io::Error::new(io::ErrorKind::WriteZero, "writer wrote zero bytes"),
                });
            }
            Ok(count) => {
                accepted += count;
                rest = &rest[count..];
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => {
                return Err(OutputFailure {
                    stream,
                    operation: FailureOperation::Write,
                    accepted,
                    error,
                });
            }
        }
    }
    // Flush interruptions retry in place, as writes do: a
    // transient `Interrupted` is not a flush-failure class.
    loop {
        match sink.flush() {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => {
                return Err(OutputFailure {
                    stream,
                    operation: FailureOperation::Flush,
                    accepted: 0,
                    error,
                });
            }
        }
    }
}

/// Writes one terminated diagnostic line to the stderr role and
/// flushes it, classified per [`write_all_classified`].
fn write_stderr_line(stderr: &mut impl Write, text: &str) -> Result<(), OutputFailure> {
    let owned;
    let bytes: &[u8] = if text.ends_with('\n') || text.is_empty() {
        if text.is_empty() {
            owned = "\n".to_string();
            owned.as_bytes()
        } else {
            text.as_bytes()
        }
    } else {
        owned = format!("{text}\n");
        owned.as_bytes()
    };
    write_all_classified(FailureStream::Stderr, stderr, bytes)
}

/// Writes every secondary-failure line to the stderr role in
/// order, stopping at the first failure: after stderr itself has
/// failed, no further write is attempted (D37).
fn write_secondary_lines(
    stderr: &mut impl Write,
    secondary: &[SecondaryFailure],
) -> Result<(), OutputFailure> {
    for failure in secondary {
        let line = format!(
            "{} hook failure: {}",
            phase_label(failure.phase()),
            failure.error().message()
        );
        write_stderr_line(stderr, &line)?;
    }
    Ok(())
}

/// The status the invocation already decided before any stream
/// write: a primary failure keeps its code, otherwise the first
/// secondary fixes it, otherwise the outcome's own binary status
/// (06.14, D25). Output failures on stderr keep this status
/// (D37); stdout failures supersede it (D36).
fn intended_status(result: &CommandOutcome<String>, secondary: &[SecondaryFailure]) -> ExitCode {
    if let Some(error) = result.failure() {
        return validated_exit_code(error.exit_code());
    }
    if let Some(first) = secondary.first() {
        return validated_exit_code(first.error().exit_code());
    }
    match result {
        CommandOutcome::Success(_) => ExitCode::SUCCESS,
        CommandOutcome::ExplicitExit(code) => crate::native_return::binary_exit_code(*code),
        // Already handled by the primary-failure return above.
        CommandOutcome::Failure(_) => ExitCode::FAILURE,
    }
}

/// Lowercase label naming the phase a secondary failure came from.
pub(crate) fn phase_label(phase: LifecyclePhase) -> &'static str {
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
/// is recorded in the SPEC-16 table and implemented (06.13, #23;
/// maintainer decision via the stage coordinator 2026-12-11 —
/// ADR-28 remains Proposed, acceptance a maintainer merge-time
/// act) at the `Console::message` capture seam, not here: during a
/// machine-mode invocation messages are captured per invocation
/// for folding into the versioned error document (suppressed on
/// success) and never reach this write path. The facade-local
/// `Machine` styling choice (06.07) guarantees no ANSI on this
/// path either way.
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

/// Output mode selected for one invocation at the execution boundary
/// (SPEC-16, #20): text unless a layer selects machine.
///
/// Resolution precedence, highest first: the command layer
/// (`#[command(machine = false)]`), then per-call `OutputMode`, then
/// the global `--json` flag, then the text default. The type's
/// default is [`Text`](OutputMode::Text); absence of a per-call
/// layer is not `Text` -- the existing entry points pass no layer
/// at all, so the `--json` flag still decides on those paths, while
/// an explicit sibling call with `Text` overrides the flag back to
/// text and `Machine` selects machine mode without any flag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OutputMode {
    /// Human-readable text output (the default).
    #[default]
    Text,
    /// Machine-readable output: success payloads follow the
    /// return-shape truth table in SPEC-17 (no payload for
    /// `()`/`ExitCode`, verbatim native `String`, JSON payload for a
    /// JSON-capable custom [`CommandOutput`](crate::CommandOutput));
    /// failures emit the one versioned structured error document.
    Machine,
}

impl OutputMode {
    /// Whether this mode selects the machine stage of the pipeline.
    pub fn is_machine(self) -> bool {
        matches!(self, Self::Machine)
    }
}

/// Which rendering of the single pipeline an invocation selected.
///
/// Text is the default every existing entry point uses. Machine
/// rendering is the stage the P3 structured-error document (#22,
/// ADR-28 proposal) attaches to, together with the #20 success
/// truth table: mode *activation* — resolving text versus machine
/// for one invocation — is owned by #20 and selects this rendering
/// at the execution boundary. Parse failures and help/version never
/// reach this stage in machine rendering (P3 decision: they stay on
/// the text path).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PipelineRendering {
    /// Human text on stdout/stderr (current behavior, unchanged).
    Text,
    /// Machine rendering: a failure emits the one versioned structured
    /// error document on stderr; success emits no document.
    Machine,
}

impl From<OutputMode> for PipelineRendering {
    fn from(mode: OutputMode) -> Self {
        match mode {
            OutputMode::Text => Self::Text,
            OutputMode::Machine => Self::Machine,
        }
    }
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
/// secondaries exist, the first secondary fixes the process status. A
/// native `ExitCode` explicit-exit status is reduced to binary
/// success/failure here (06.14, D25); classified codes (standard or
/// validated custom) keep their value.
pub(crate) fn render_text_with_secondary(
    result: CommandOutcome<String>,
    secondary: &[SecondaryFailure],
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> ExitCode {
    render_with_secondary_and_rendering(
        result,
        secondary,
        &[],
        PipelineRendering::Text,
        stdout,
        stderr,
    )
}

/// The pipeline's rendering stage under an explicit rendering.
///
/// Text rendering is exactly [`render_text_with_secondary`]'s behavior.
/// Machine rendering differs only on failure (P3/ADR-28 proposal): the
/// primary failure (if any), every secondary failure, and the folded
/// diagnostics become one [`MachineErrorDocument`] written once to
/// stderr and terminated once, so the whole stderr stream is that one
/// parseable document; a primary success payload still goes to stdout
/// first, as in text rendering. With no primary failure and no
/// secondaries no document exists and machine rendering is the text
/// success rendering. Status precedence is unchanged: a primary
/// failure keeps its code, otherwise the first secondary fixes it.
/// Custom codes were validated at construction (06.14), so the
/// status the document reports is the status the process returns:
/// no post-document collapse and never a second stderr line.
///
/// Output failures classify here (06.17, D36/D37): every framework
/// write flushes after writing, and a failure names its stream,
/// operation, and accepted-byte count via [`OutputFailure`]. On
/// the stdout role the failure fixes the status itself (141 for an
/// immediate broken pipe, 1 otherwise) and its diagnostic leads
/// the stderr reporting — a text line, or a folded `error`
/// diagnostic appended to the machine document (with `error: null`
/// when no primary `CommandError` exists). On the stderr role the
/// failure is never retried: writing stops and the status already
/// decided stands.
pub(crate) fn render_with_secondary_and_rendering(
    result: CommandOutcome<String>,
    secondary: &[SecondaryFailure],
    diagnostics: &[MachineDiagnostic],
    rendering: PipelineRendering,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> ExitCode {
    // Secondary-failure precedence (#209, SPEC-15/SPEC-17), decided
    // before any stream write so a stderr failure can keep it (D37).
    let intended = intended_status(&result, secondary);
    let primary_is_failure = matches!(result, CommandOutcome::Failure(_));
    if rendering == PipelineRendering::Machine && (primary_is_failure || !secondary.is_empty()) {
        let stdout_failure = match &result {
            CommandOutcome::Success(text) => {
                write_all_classified(FailureStream::Stdout, stdout, text.as_bytes()).err()
            }
            _ => None,
        };
        let mut folded: Vec<MachineDiagnostic> = diagnostics.to_vec();
        if let Some(failure) = &stdout_failure {
            folded.push(MachineDiagnostic::new(
                MessageLevel::Error,
                failure.diagnostic(),
            ));
        }
        let document = MachineErrorDocument::new(result.failure(), secondary, &folded);
        let rendered = format!("{}\n", document.render_json());
        // Every code in the document was validated at construction
        // (06.14), so a document failure's reported status is
        // returned directly: no collapse, and no second stderr
        // line can follow the one document. One write attempt: if
        // it fails, the status already decided — the primary code,
        // or the stdout mapping — stands and nothing retries (D37).
        let _ = write_all_classified(FailureStream::Stderr, stderr, rendered.as_bytes());
        return match stdout_failure {
            Some(failure) => failure.status(),
            None => intended,
        };
    }
    match &result {
        CommandOutcome::Success(text) => {
            match write_all_classified(FailureStream::Stdout, stdout, text.as_bytes()) {
                Ok(()) => {
                    let _ = write_secondary_lines(stderr, secondary);
                    intended
                }
                Err(failure) => {
                    if rendering == PipelineRendering::Machine {
                        // Machine success fallthrough has no primary
                        // failure and no secondaries, but an
                        // undelivered payload is a failure: fold the
                        // output diagnostic into one document.
                        let mut folded: Vec<MachineDiagnostic> = diagnostics.to_vec();
                        folded.push(MachineDiagnostic::new(
                            MessageLevel::Error,
                            failure.diagnostic(),
                        ));
                        let document =
                            MachineErrorDocument::new(result.failure(), secondary, &folded);
                        let rendered = format!("{}\n", document.render_json());
                        let _ = write_all_classified(
                            FailureStream::Stderr,
                            stderr,
                            rendered.as_bytes(),
                        );
                        return failure.status();
                    }
                    // The output diagnostic leads; secondaries still
                    // follow where stderr accepts writes. If the
                    // diagnostic itself fails, stderr has failed:
                    // stop without retrying (D37).
                    if write_stderr_line(stderr, &failure.diagnostic()).is_err() {
                        return failure.status();
                    }
                    let _ = write_secondary_lines(stderr, secondary);
                    failure.status()
                }
            }
        }
        // Native ExitCode returns reduce to binary success/failure
        // (06.14, D25) in both renderings; the conversion in the
        // normalization stage already reduced preserved returns, and
        // reducing again here keeps directly constructed explicit
        // exits on the same rule.
        CommandOutcome::ExplicitExit(_) => {
            let _ = write_secondary_lines(stderr, secondary);
            intended
        }
        CommandOutcome::Failure(error) => {
            // Once stderr fails, no secondary line is attempted
            // and the primary code stands (D37).
            if write_stderr_line(stderr, error.message()).is_err() {
                return intended;
            }
            let _ = write_secondary_lines(stderr, secondary);
            intended
        }
    }
}

/// Normalization stage of the single output pipeline (#10 / 06.02): maps
/// the dispatch result to the core outcome. Display text is already
/// formatted and passes verbatim; a returned native value is normalized
/// by type identity; an `Err` is already classified. This is the sole
/// conversion site — the process and captured entry points below share
/// it, so their rendering cannot diverge. Typed native values are
/// preserved here before this conversion (06.08); the typed-secret
/// redaction boundary (06.16, #26) applies at the same stage, before
/// any stream write, replacing a secret-carrying failure with the
/// fixed secret failure (see `secret`).
fn normalize_sync_outcome(
    result: Result<SyncOutcome, CommandError>,
    rendering: PipelineRendering,
) -> CommandOutcome<String> {
    match result {
        // Display text (help/version) is the recorded exception: it
        // stays display text on stdout under every rendering (D17)
        // and never reaches machine normalization.
        Ok(SyncOutcome::Display(text)) => CommandOutcome::Success(text),
        Ok(SyncOutcome::Returned(value)) => {
            let preserved = crate::native_return::preserve_erased_native_return(value);
            match rendering {
                PipelineRendering::Text => preserved.into_outcome(),
                PipelineRendering::Machine => preserved.into_machine_outcome(),
            }
        }
        // A classified failure whose source chain carries a typed
        // secret is replaced by the fixed secret failure (#26)
        // before any stream write, in either rendering.
        Err(error) => CommandOutcome::Failure(crate::secret::replace_secret_failure(error)),
    }
}

/// The single output pipeline (#10 / 06.02): normalization first, then
/// rendering and stream write (including secondary-failure reporting),
/// yielding the process status those stages decide. Entry points differ
/// only in sink binding; no other code renders a native outcome.
/// The single pipeline under an explicit rendering and folded
/// diagnostics: the seam mode activation (#20) selects machine
/// rendering through, without a second pipeline. The text entry
/// points below delegate here with `PipelineRendering::Text` and no
/// diagnostics, preserving their exact previous behavior.
pub(crate) fn run_text_pipeline_with_rendering(
    result: Result<SyncOutcome, CommandError>,
    secondary: &[SecondaryFailure],
    diagnostics: &[MachineDiagnostic],
    rendering: PipelineRendering,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> ExitCode {
    render_with_secondary_and_rendering(
        normalize_sync_outcome(result, rendering),
        secondary,
        diagnostics,
        rendering,
        stdout,
        stderr,
    )
}

/// Applies the process result policy including secondary after/finally
/// failures under an explicit rendering and folded diagnostics (the
/// mode activation wiring, #20): the primary outcome is rendered
/// first, secondaries follow on stderr in deterministic order, and
/// the exit status follows the secondary-failure precedence rule
/// (see [`render_text_with_secondary`]). The pipeline flushes
/// every framework write it performs and classifies write/flush
/// failures itself (06.17); this boundary only binds the locked
/// process streams — it never retries a failed stream.
pub(crate) fn write_process_result_full_with_rendering(
    result: Result<SyncOutcome, CommandError>,
    secondary: &[SecondaryFailure],
    diagnostics: &[MachineDiagnostic],
    rendering: PipelineRendering,
) -> ExitCode {
    // Secondary-failure precedence (#209).
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    run_text_pipeline_with_rendering(
        result,
        secondary,
        diagnostics,
        rendering,
        &mut stdout,
        &mut stderr,
    )
}

/// Renders a process result into captured buffers instead of process
/// streams, for in-process execution, under an explicit rendering
/// and folded diagnostics (the mode activation wiring, #20).
pub(crate) fn render_captured_with_rendering(
    result: Result<SyncOutcome, CommandError>,
    secondary: &[SecondaryFailure],
    diagnostics: &[MachineDiagnostic],
    rendering: PipelineRendering,
    stdout: &mut Vec<u8>,
    stderr: &mut Vec<u8>,
) -> ExitCode {
    run_text_pipeline_with_rendering(result, secondary, diagnostics, rendering, stdout, stderr)
}

#[cfg(test)]
mod tests;
