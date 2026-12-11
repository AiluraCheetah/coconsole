//! The single output pipeline: normalization, rendering, secondary
//! reporting, and process-status mapping for both entry points.

use std::io::{self, Write};
use std::process::ExitCode;

use crate::core_contracts::error::CommandError;
use crate::core_contracts::outcome::{CommandOutcome, SecondaryFailure};
use crate::execution::SyncOutcome;
use crate::machine_error::MachineDiagnostic;
use crate::native_return::PreservedNative;

use super::mode::PipelineRendering;
use super::normalize::normalize_sync_outcome;
use super::render::{render_text_with_secondary, render_with_secondary_and_rendering};

/// The single output pipeline: normalization first, then
/// rendering and stream write (including secondary-failure reporting),
/// yielding the process status those stages decide. Entry points differ
/// only in sink binding and in how an `io` failure at this boundary is
/// surfaced; no other code renders a native outcome.
/// The single pipeline under an explicit rendering and folded
/// diagnostics: the seam mode activation selects machine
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
/// mode activation wiring): the primary outcome is rendered
/// first, secondaries follow on stderr in deterministic order, and
/// the exit status follows the secondary-failure precedence rule
/// (see [`render_text_with_secondary`]).
pub(crate) fn write_process_result_full_with_rendering(
    result: Result<SyncOutcome, CommandError>,
    secondary: &[SecondaryFailure],
    diagnostics: &[MachineDiagnostic],
    rendering: PipelineRendering,
) -> ExitCode {
    // Secondary-failure precedence.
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
/// and folded diagnostics (the mode activation wiring).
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
