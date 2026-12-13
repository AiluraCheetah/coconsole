//! Rendering outcomes with secondary failures into text or machine
//! payloads.
//!
//! A write or flush failure at this stage is classified per stream
//! and failure class and mapped to a status here: an immediate
//! stdout broken pipe — at write or at flush — maps to 141, a
//! partial stdout write and every other stdout failure map to
//! failure (1), each class with its own diagnostic; a stderr
//! failure is never retried and the status already decided stands.

use std::io::{self, Write};
use std::process::ExitCode;

use thiserror::Error;

use crate::console::MessageLevel;
use crate::core_contracts::outcome::{CommandOutcome, SecondaryFailure};
use crate::machine_error::{MachineDiagnostic, render_error_document_borrowed};

use super::message::{phase_label, write_terminated_message};
use super::mode::{PipelineRendering, StyledStreams};
use super::normalize::strip_ansi;

/// Writes a native outcome to the appropriate stream and chooses its process
/// status. Write and flush failures are classified per stream and
/// failure class and mapped to a status instead of propagating:
/// stdout failures report their class on stderr where it accepts
/// writes, and a stderr failure keeps the status already decided
/// without any retry. No formatting or machine envelope is added
/// here. Native `String` returns arrive already newline-terminated
/// by normalization (see [`PreservedNative::into_outcome`]); display
/// text (help/version) is written verbatim.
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
/// construction against the per-platform range,
/// so every code a `CommandError` can carry is representable as a
/// `u8`; no late rejection or collapse remains at rendering.
pub(super) fn validated_exit_code(code: u16) -> ExitCode {
    ExitCode::from(u8::try_from(code).expect("error codes are validated at construction"))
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

/// One framework write/flush failure, classified per stream and
/// failure class. The `Display` text is the distinct diagnostic
/// naming the class: one text line in text rendering, the same
/// text folded into the machine document's diagnostics in machine
/// rendering.
#[derive(Debug, Error)]
enum OutputFailure {
    /// The sink accepted no bytes before failing.
    #[error("could not write command result to {stream}: {error}")]
    Write {
        /// Stream role label (`stdout` or `stderr`).
        stream: &'static str,
        /// The underlying write error.
        #[source]
        error: io::Error,
    },
    /// The sink accepted some bytes before failing; accepted
    /// bytes cannot be retracted.
    #[error(
        "could not write command result to {stream}: partial write after {accepted} {unit}: {error}"
    )]
    PartialWrite {
        /// Stream role label (`stdout` or `stderr`).
        stream: &'static str,
        /// Bytes accepted before the failure.
        accepted: usize,
        /// `byte` for one accepted byte, `bytes` otherwise.
        unit: &'static str,
        /// The underlying write error.
        #[source]
        error: io::Error,
    },
    /// Bytes the sink accepted could not be flushed to it.
    #[error("could not flush command result to {stream}: {error}")]
    Flush {
        /// Stream role label (`stdout` or `stderr`).
        stream: &'static str,
        /// The underlying flush error.
        #[source]
        error: io::Error,
    },
}

impl OutputFailure {
    /// Builds the write-failure variant for `accepted` bytes
    /// accepted before `error`.
    fn write_failure(stream: FailureStream, accepted: usize, error: io::Error) -> Self {
        if accepted > 0 {
            Self::PartialWrite {
                stream: stream.label(),
                accepted,
                unit: if accepted == 1 { "byte" } else { "bytes" },
                error,
            }
        } else {
            Self::Write {
                stream: stream.label(),
                error,
            }
        }
    }

    /// The process status this failure fixes on the stdout role:
    /// an immediate broken pipe — at write, before any byte was
    /// accepted, or at flush — maps to 141, the shell SIGPIPE
    /// convention; a partial write and every other failure map
    /// to general failure. Never consulted for stderr failures,
    /// where the status already decided stands.
    fn status(&self) -> ExitCode {
        match self {
            Self::PartialWrite { .. } => ExitCode::FAILURE,
            Self::Write { error, .. } | Self::Flush { error, .. }
                if error.kind() == io::ErrorKind::BrokenPipe =>
            {
                ExitCode::from(141)
            }
            Self::Write { .. } | Self::Flush { .. } => ExitCode::FAILURE,
        }
    }

    /// The distinct diagnostic naming this class.
    fn diagnostic(&self) -> String {
        self.to_string()
    }
}

/// Writes all of `bytes` to one framework stream and flushes it, so
/// a returned write is a delivered write. On stdout an
/// `Interrupted` write or flush retries in place, as `write_all`
/// does; on stderr any error — `Interrupted` included — stops
/// reporting. A zero-byte accept is a write failure; any failure
/// is classified with the byte count accepted before it.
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
                return Err(OutputFailure::write_failure(
                    stream,
                    accepted,
                    io::Error::new(io::ErrorKind::WriteZero, "writer wrote zero bytes"),
                ));
            }
            Ok(count) => {
                accepted += count;
                rest = &rest[count..];
            }
            // Interrupted retries in place on stdout only: on
            // stderr any error stops reporting (no retry), keeping
            // the status already decided.
            Err(error)
                if error.kind() == io::ErrorKind::Interrupted
                    && stream == FailureStream::Stdout => {}
            Err(error) => return Err(OutputFailure::write_failure(stream, accepted, error)),
        }
    }
    flush_classified(stream, sink)
}

/// Flushes one framework stream, retrying `Interrupted` in place
/// and classifying any other failure as the flush class.
fn flush_classified(stream: FailureStream, sink: &mut impl Write) -> Result<(), OutputFailure> {
    loop {
        match sink.flush() {
            Ok(()) => return Ok(()),
            Err(error)
                if error.kind() == io::ErrorKind::Interrupted
                    && stream == FailureStream::Stdout => {}
            Err(error) => {
                return Err(OutputFailure::Flush {
                    stream: stream.label(),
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
    let bytes: &[u8] = if text.is_empty() {
        owned = "\n".to_string();
        owned.as_bytes()
    } else if text.ends_with('\n') {
        text.as_bytes()
    } else {
        owned = format!("{text}\n");
        owned.as_bytes()
    };
    write_all_classified(FailureStream::Stderr, stderr, bytes)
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
) -> ExitCode {
    render_with_secondary_and_styling(
        result,
        secondary,
        diagnostics,
        rendering,
        StyledStreams::default(),
        stdout,
        stderr,
    )
}

/// Writes one secondary failure line without building it: the phase
/// label, separator and message stream straight to `stderr`, with
/// the message terminated exactly once (see `write_terminated_message`).
fn write_secondary_failure(
    stderr: &mut impl Write,
    failure: &SecondaryFailure,
    styled: bool,
) -> io::Result<()> {
    stderr.write_all(phase_label(failure.phase()).as_bytes())?;
    stderr.write_all(b" hook failure: ")?;
    if styled || !cfg!(feature = "color") {
        write_terminated_message(stderr, failure.error().message())
    } else {
        let message = strip_ansi(failure.error().message());
        write_terminated_message(stderr, &message)
    }
}

/// Writes every secondary-failure line in order, flushing per
/// line, stopping at the first failure: after stderr itself has
/// failed, no further write is attempted.
fn write_secondary_lines(
    stderr: &mut impl Write,
    secondary: &[SecondaryFailure],
    styled: bool,
) -> Result<(), OutputFailure> {
    for failure in secondary {
        write_secondary_failure(stderr, failure, styled)
            .map_err(|error| OutputFailure::write_failure(FailureStream::Stderr, 0, error))?;
        flush_classified(FailureStream::Stderr, stderr)?;
    }
    Ok(())
}

/// The status the invocation already decided before any stream
/// write: a primary failure keeps its code, otherwise the first
/// secondary fixes it, otherwise the outcome's own binary status.
/// Output failures on stderr keep this status; stdout failures
/// supersede it.
fn intended_status(result: &CommandOutcome<String>, secondary: &[SecondaryFailure]) -> ExitCode {
    if let Some(error) = result.failure() {
        return validated_exit_code(error.exit_code());
    }
    if let Some(first) = secondary.first() {
        return validated_exit_code(first.error().exit_code());
    }
    match result {
        CommandOutcome::Success(_) => ExitCode::SUCCESS,
        CommandOutcome::ExplicitExit(code) => super::native_return::binary_exit_code(*code),
        // Established by the primary-failure return above: a
        // Failure outcome never reaches this match.
        CommandOutcome::Failure(_) => {
            unreachable!("primary failures return through the failure check above")
        }
    }
}

pub(crate) fn render_with_secondary_and_styling(
    result: CommandOutcome<String>,
    secondary: &[SecondaryFailure],
    diagnostics: &[MachineDiagnostic],
    rendering: PipelineRendering,
    styled: StyledStreams,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> ExitCode {
    // Secondary-failure precedence (see module doc), decided
    // before any stream write so a stderr failure can keep it.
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
        let rendered = format!(
            "{}\n",
            render_error_document_borrowed(
                result.failure(),
                secondary,
                &folded,
                !(styled.stderr || !cfg!(feature = "color")),
            )
        );
        // One write attempt: if it fails, the status already
        // decided — the primary code, or the stdout mapping —
        // stands and nothing retries.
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
                    let _ = write_secondary_lines(stderr, secondary, styled.stderr);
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
                        let rendered = format!(
                            "{}\n",
                            render_error_document_borrowed(
                                result.failure(),
                                secondary,
                                &folded,
                                !(styled.stderr || !cfg!(feature = "color")),
                            )
                        );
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
                    // stop without retrying.
                    if write_stderr_line(stderr, &failure.diagnostic()).is_err() {
                        return failure.status();
                    }
                    let _ = write_secondary_lines(stderr, secondary, styled.stderr);
                    failure.status()
                }
            }
        }
        // Native ExitCode returns reduce to binary success/failure
        // in both renderings; the conversion in the normalization
        // stage already reduced preserved returns, and reducing
        // again here keeps directly constructed explicit exits on
        // the same rule.
        CommandOutcome::ExplicitExit(_) => {
            let _ = write_secondary_lines(stderr, secondary, styled.stderr);
            intended
        }
        CommandOutcome::Failure(error) => {
            // Once stderr fails, no secondary line is attempted
            // and the primary code stands.
            if write_stderr_line(stderr, error.message()).is_err() {
                return intended;
            }
            let _ = write_secondary_lines(stderr, secondary, styled.stderr);
            intended
        }
    }
}
