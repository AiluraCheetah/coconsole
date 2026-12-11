//! Rendering outcomes with secondary failures into text or machine
//! payloads.

use std::io::{self, Write};
use std::process::ExitCode;

use crate::core_contracts::error::CommandError;
use crate::core_contracts::lifecycle::LifecyclePhase;
use crate::core_contracts::outcome::{CommandOutcome, SecondaryFailure};
use crate::machine_error::{MachineDiagnostic, MachineErrorDocument};

use super::message::{phase_label, write_terminated_message};
use super::mode::PipelineRendering;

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
/// construction against the per-platform range,
/// so every code a `CommandError` can carry is representable as a
/// `u8`; no late rejection or collapse remains at rendering.
pub(super) fn validated_exit_code(code: u16) -> ExitCode {
    ExitCode::from(u8::try_from(code).expect("error codes are validated at construction"))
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
/// success/failure here; classified codes (standard or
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
/// Machine rendering differs only on failure: the
/// primary failure (if any), every secondary failure, and the folded
/// diagnostics become one [`MachineErrorDocument`] written once to
/// stderr and terminated once, so the whole stderr stream is that one
/// parseable document; a primary success payload still goes to stdout
/// first, as in text rendering. With no primary failure and no
/// secondaries no document exists and machine rendering is the text
/// success rendering. Status precedence is unchanged: a primary
/// failure keeps its code, otherwise the first secondary fixes it.
/// Custom codes were validated at construction, so the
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
    // Secondary-failure precedence (see module doc).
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
        //, so the reported status is returned directly: no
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
        // in both renderings; the conversion in the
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
