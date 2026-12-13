//! The single output pipeline: normalization, rendering, secondary
//! reporting, and process-status mapping for both entry points.

use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

use crate::core_contracts::error::CommandError;
use crate::core_contracts::outcome::SecondaryFailure;
use crate::execution::SyncOutcome;
use crate::machine_error::MachineDiagnostic;

use super::mode::{PipelineRendering, StyledStreams};
use super::normalize::normalize_sync_outcome;
use super::render::render_with_secondary_and_styling;

/// The single output pipeline: normalization first, then
/// rendering and stream write (including secondary-failure reporting),
/// yielding the process status those stages decide. Entry points differ
/// only in sink binding; no other code renders a native outcome.
/// Write and flush failures classify at the rendering stage (see
/// `render`): stdout failures fix their mapped status and report
/// on stderr where it accepts writes, and a stderr failure keeps
/// the decided status without any retry. Mode activation
/// selects machine rendering through `rendering` (with folded
/// diagnostics passed through), without a second pipeline; the text
/// entry points below delegate here with `PipelineRendering::Text`
/// and no diagnostics, preserving their exact previous behavior.
pub(crate) fn run_pipeline_with_rendering(
    result: Result<SyncOutcome, CommandError>,
    secondary: &[SecondaryFailure],
    diagnostics: &[MachineDiagnostic],
    rendering: PipelineRendering,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> ExitCode {
    run_pipeline_with_styling(
        result,
        secondary,
        diagnostics,
        rendering,
        StyledStreams::default(),
        stdout,
        stderr,
    )
}

fn run_pipeline_with_styling(
    result: Result<SyncOutcome, CommandError>,
    secondary: &[SecondaryFailure],
    diagnostics: &[MachineDiagnostic],
    rendering: PipelineRendering,
    styled: StyledStreams,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> ExitCode {
    render_with_secondary_and_styling(
        normalize_sync_outcome(result, rendering, styled),
        secondary,
        diagnostics,
        rendering,
        styled,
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
    // Styled output is a process-entry decision (ADR-31): terminal
    // streams in text rendering only; machine rendering stays plain.
    let styled = if rendering == PipelineRendering::Machine {
        StyledStreams::default()
    } else {
        let env = EnvStyling::read();
        StyledStreams {
            stdout: env.allowed(io::stdout().is_terminal()),
            stderr: env.allowed(io::stderr().is_terminal()),
        }
    };
    // Secondary-failure precedence. The pipeline flushes every
    // framework write it performs and classifies failures itself;
    // this boundary only binds the locked process streams — it
    // never retries a failed stream.
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    run_pipeline_with_styling(
        result,
        secondary,
        diagnostics,
        rendering,
        styled,
        &mut stdout,
        &mut stderr,
    )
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
    run_pipeline_with_rendering(result, secondary, diagnostics, rendering, stdout, stderr)
}

/// Environment styling inputs for one process invocation, read a
/// single time and shared by both streams. The rules replicate
/// Clap's terminal detection (ADR-31): a non-empty `NO_COLOR`
/// forbids styling (even over `CLICOLOR_FORCE`); a non-zero
/// `CLICOLOR_FORCE` forces it even off-terminal; `CLICOLOR=0` and a
/// missing or `dumb` `TERM` forbid it; otherwise the stream must be
/// a terminal. Non-UTF-8 values read as absent, matching
/// `std::env::var(...).ok()` semantics.
struct EnvStyling {
    clicolor_force: bool,
    no_color: bool,
    clicolor_zero: bool,
    term_missing_or_dumb: bool,
}

impl EnvStyling {
    fn read() -> Self {
        fn present(name: &str) -> Option<String> {
            std::env::var(name).ok()
        }
        Self {
            clicolor_force: present("CLICOLOR_FORCE").is_some_and(|value| value != "0"),
            no_color: present("NO_COLOR").is_some_and(|value| !value.is_empty()),
            clicolor_zero: present("CLICOLOR").is_some_and(|value| value == "0"),
            term_missing_or_dumb: present("TERM").is_none_or(|value| value == "dumb"),
        }
    }

    fn allowed(&self, is_terminal: bool) -> bool {
        styled_allowed(
            is_terminal,
            self.clicolor_force,
            self.no_color,
            self.clicolor_zero,
            self.term_missing_or_dumb,
        )
    }
}

pub(super) fn styled_allowed(
    is_terminal: bool,
    clicolor_force: bool,
    no_color: bool,
    clicolor_zero: bool,
    term_missing_or_dumb: bool,
) -> bool {
    if no_color {
        return false;
    }
    if clicolor_force {
        return true;
    }
    if clicolor_zero || term_missing_or_dumb {
        return false;
    }
    is_terminal
}
