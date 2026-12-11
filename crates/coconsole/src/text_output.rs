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
    NativeReturn, NativeValue, PreservedNative, invoke_native, invoke_native_async,
    invoke_native_async_erased, invoke_native_erased, normalize_command_output,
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

/// Which rendering of the single pipeline an invocation selected.
///
/// Text is the default every existing entry point uses. Machine
/// rendering is the stage the P3 structured-error document (#22,
/// ADR-28 proposal) attaches to: mode *activation* — resolving text
/// versus machine for one invocation — is owned by #20, so no entry
/// point selects `Machine` yet; the pipeline branch exists and is
/// exercised directly until that wiring lands. Parse failures and
/// help/version never reach this stage in machine rendering (P3
/// decision: they stay on the text path).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PipelineRendering {
    /// Human text on stdout/stderr (current behavior, unchanged).
    Text,
    /// Machine rendering: a failure emits the one versioned structured
    /// error document on stderr; success emits no document.
    Machine,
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
/// failure keeps its code, otherwise the first secondary fixes it,
/// and an out-of-range code is still rejected only after the failure
/// has been reported.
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
        return match primary {
            Some(error) => portable_exit_code(error.exit_code()),
            None => portable_exit_code(
                secondary
                    .first()
                    .expect("machine document requires a failure or a secondary")
                    .error()
                    .exit_code(),
            ),
        };
    }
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
fn normalize_sync_outcome(result: Result<SyncOutcome, CommandError>) -> CommandOutcome<String> {
    match result {
        Ok(SyncOutcome::Display(text)) => CommandOutcome::Success(text),
        Ok(SyncOutcome::Returned(value)) => normalize_native_return(value),
        Err(error) => CommandOutcome::Failure(error),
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
        normalize_sync_outcome(result),
        secondary,
        diagnostics,
        rendering,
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
) -> ExitCode {
    write_process_result_full_with_rendering(result, secondary, &[], PipelineRendering::Text)
}

/// [`write_process_result_full`] under an explicit rendering and
/// folded diagnostics, for the mode activation wiring (#20).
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
/// streams, for in-process execution.
pub(crate) fn render_captured(
    result: Result<SyncOutcome, CommandError>,
    secondary: &[SecondaryFailure],
    stdout: &mut Vec<u8>,
    stderr: &mut Vec<u8>,
) -> ExitCode {
    render_captured_with_rendering(
        result,
        secondary,
        &[],
        PipelineRendering::Text,
        stdout,
        stderr,
    )
}

/// [`render_captured`] under an explicit rendering and folded
/// diagnostics, for the mode activation wiring (#20).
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
mod tests {
    use super::*;
    use crate::execution::SyncOutcome;
    use std::any::Any;

    #[test]
    fn write_process_result_full_returns_the_native_exit_code() {
        let returned = SyncOutcome::Returned(Box::new(ExitCode::from(3)) as Box<dyn Any>);
        assert_eq!(
            write_process_result_full(Ok(returned), &[]),
            ExitCode::from(3)
        );

        let shown = SyncOutcome::Display(String::new());
        assert_eq!(write_process_result_full(Ok(shown), &[]), ExitCode::SUCCESS);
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
        let code = run_text_pipeline_with_rendering(
            Ok(SyncOutcome::Display("help\n".to_string())),
            &[],
            &[],
            PipelineRendering::Text,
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
        let code = run_text_pipeline_with_rendering(
            Ok(returned),
            &[],
            &[],
            PipelineRendering::Text,
            &mut out,
            &mut err,
        )
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(String::from_utf8(out).unwrap(), "value\n");
        assert!(err.is_empty());

        // An unsupported returned type fails the invocation inside the
        // pipeline: nothing reaches stdout, the diagnostic uses stderr.
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let returned = SyncOutcome::Returned(Box::new(17_u16) as Box<dyn Any>);
        let code = run_text_pipeline_with_rendering(
            Ok(returned),
            &[],
            &[],
            PipelineRendering::Text,
            &mut out,
            &mut err,
        )
        .unwrap();
        assert_eq!(code, ExitCode::FAILURE);
        assert!(out.is_empty());
        assert!(
            String::from_utf8(err)
                .unwrap()
                .contains("unsupported handler return")
        );

        // A classified Err keeps its message and portable status.
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_text_pipeline_with_rendering(
            Err(CommandError::invalid_usage("bad argument")),
            &[],
            &[],
            PipelineRendering::Text,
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
    fn machine_failure_writes_one_versioned_document_and_keeps_primary_code() {
        // P3 (ADR-28 proposal): in machine rendering a primary failure
        // plus folded secondaries and diagnostics is one JSON document
        // as the whole stderr payload, terminated once; stdout stays
        // untouched and the primary code stands.
        let mut stdout: Vec<u8> = Vec::new();
        let mut stderr: Vec<u8> = Vec::new();
        let secondaries = [secondary(
            LifecyclePhase::Finally,
            CommandError::custom(7, "cleanup failed"),
        )];
        let diagnostics = [MachineDiagnostic::new(MessageLevel::Warning, "heads up")];
        let code = render_with_secondary_and_rendering(
            CommandOutcome::Failure(CommandError::general("handler failed")),
            &secondaries,
            &diagnostics,
            PipelineRendering::Machine,
            &mut stdout,
            &mut stderr,
        )
        .unwrap();
        assert_eq!(code, ExitCode::FAILURE);
        assert!(stdout.is_empty());
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"general_failure\",\
             \"message\":\"handler failed\",\"exit_code\":1},\
             \"secondary_failures\":[{\"phase\":\"finally\",\"kind\":\"custom\",\
             \"message\":\"cleanup failed\",\"exit_code\":7}],\
             \"diagnostics\":[{\"level\":\"warning\",\"message\":\"heads up\"}]}\n"
        );
    }

    #[test]
    fn machine_secondaries_without_primary_emit_null_error_and_first_secondary_code() {
        let mut stdout: Vec<u8> = Vec::new();
        let mut stderr: Vec<u8> = Vec::new();
        let secondaries = [secondary(
            LifecyclePhase::Finally,
            CommandError::custom(3, "cleanup failed"),
        )];
        let code = render_with_secondary_and_rendering(
            CommandOutcome::Success("done\n".to_string()),
            &secondaries,
            &[],
            PipelineRendering::Machine,
            &mut stdout,
            &mut stderr,
        )
        .unwrap();
        assert_eq!(code, ExitCode::from(3));
        assert_eq!(String::from_utf8(stdout).unwrap(), "done\n");
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            "{\"version\":\"1.0.0\",\"error\":null,\
             \"secondary_failures\":[{\"phase\":\"finally\",\"kind\":\"custom\",\
             \"message\":\"cleanup failed\",\"exit_code\":3}],\
             \"diagnostics\":[]}\n"
        );
    }

    #[test]
    fn machine_success_without_failures_emits_no_document() {
        let mut stdout: Vec<u8> = Vec::new();
        let mut stderr: Vec<u8> = Vec::new();
        let code = render_with_secondary_and_rendering(
            CommandOutcome::Success("done\n".to_string()),
            &[],
            &[],
            PipelineRendering::Machine,
            &mut stdout,
            &mut stderr,
        )
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(String::from_utf8(stdout).unwrap(), "done\n");
        assert!(stderr.is_empty());
    }
}
