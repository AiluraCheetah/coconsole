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
//! redaction boundary (06.16, #26) sits at the same normalization
//! stage, before any stream write: a [`Secret`](crate::Secret) reaching
//! this stage fails the invocation instead of rendering.

use std::{
    io::{self, Write},
    process::ExitCode,
};

use crate::core_contracts::{
    error::CommandError,
    lifecycle::LifecyclePhase,
    outcome::{CommandOutcome, SecondaryFailure},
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

/// Returns the process status for a classified error's code.
///
/// Standard codes are `1`/`2` and custom codes are validated at
/// construction against the per-platform range (06.14, D24-D26),
/// so every code a `CommandError` can carry is representable as a
/// `u8`; no late rejection or collapse remains at rendering.
fn validated_exit_code(code: u16) -> ExitCode {
    ExitCode::from(u8::try_from(code).expect("error codes are validated at construction (06.14)"))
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
) -> io::Result<ExitCode> {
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
pub(crate) fn render_with_secondary_and_rendering(
    result: CommandOutcome<String>,
    secondary: &[SecondaryFailure],
    diagnostics: &[MachineDiagnostic],
    rendering: PipelineRendering,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> io::Result<ExitCode> {
    // Secondary-failure precedence (#209, SPEC-15/SPEC-17).
    let primary_is_failure = matches!(result, CommandOutcome::Failure(_));
    if rendering == PipelineRendering::Machine && (primary_is_failure || !secondary.is_empty()) {
        if let CommandOutcome::Success(text) = &result {
            stdout.write_all(text.as_bytes())?;
        }
        let primary = result.failure();
        let document = MachineErrorDocument::new(primary, secondary, diagnostics);
        let rendered = document.render_json();
        stderr.write_all(rendered.as_bytes())?;
        stderr.write_all(b"\n")?;
        // Every code in the document was validated at construction
        // (06.14), so the reported status is returned directly: no
        // collapse, and no second stderr line can follow the one
        // document.
        return Ok(match primary {
            Some(error) => validated_exit_code(error.exit_code()),
            None => validated_exit_code(
                secondary
                    .first()
                    .expect("machine document requires a failure or a secondary")
                    .error()
                    .exit_code(),
            ),
        });
    }
    let mut code = match result {
        CommandOutcome::Success(text) => {
            stdout.write_all(text.as_bytes())?;
            Ok(ExitCode::SUCCESS)
        }
        // Native ExitCode returns reduce to binary success/failure
        // (06.14, D25) in both renderings; the conversion in the
        // normalization stage already reduced preserved returns, and
        // reducing again here keeps directly constructed explicit
        // exits on the same rule.
        CommandOutcome::ExplicitExit(code) => Ok(crate::native_return::binary_exit_code(code)),
        CommandOutcome::Failure(error) => {
            write_terminated_message(stderr, error.message())?;
            Ok(validated_exit_code(error.exit_code()))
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
        code = Ok(validated_exit_code(first.error().exit_code()));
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
/// only in sink binding and in how an `io` failure at this boundary is
/// surfaced; no other code renders a native outcome.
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
) -> io::Result<ExitCode> {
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
/// (see [`render_text_with_secondary`]).
pub(crate) fn write_process_result_full_with_rendering(
    result: Result<SyncOutcome, CommandError>,
    secondary: &[SecondaryFailure],
    diagnostics: &[MachineDiagnostic],
    rendering: PipelineRendering,
) -> ExitCode {
    // Secondary-failure precedence (#209).
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    match run_text_pipeline_with_rendering(
        result,
        secondary,
        diagnostics,
        rendering,
        &mut stdout,
        &mut stderr,
    )
    .and_then(|code| {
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
    match run_text_pipeline_with_rendering(
        result,
        secondary,
        diagnostics,
        rendering,
        stdout,
        stderr,
    ) {
        Ok(code) => code,
        Err(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests;
