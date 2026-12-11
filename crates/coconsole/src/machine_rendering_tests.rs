//! Pipeline machine-rendering pins (#22 / 06.12, ADR-28 proposal).
//!
//! Split out of `text_output` tests following the
//! `secondary_failure_reporting_tests` precedent: these cases pin the
//! machine branch of the single pipeline without growing that file.

use std::io::{self, ErrorKind, Write};
use std::process::ExitCode;

use coconsole_core::{
    error::CommandError,
    lifecycle::{LifecyclePhase, SecondaryFailure},
    outcome::CommandOutcome,
};

use crate::console::MessageLevel;
use crate::machine_error::MachineDiagnostic;
use crate::text_output::{PipelineRendering, render_with_secondary_and_rendering};

fn secondary(phase: LifecyclePhase, error: CommandError) -> SecondaryFailure {
    SecondaryFailure::new(phase, error)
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
        CommandError::custom(7, "cleanup failed").unwrap(),
    )];
    let diagnostics = [MachineDiagnostic::new(MessageLevel::Warning, "heads up")];
    let code = render_with_secondary_and_rendering(
        CommandOutcome::Failure(CommandError::general("handler failed")),
        &secondaries,
        &diagnostics,
        PipelineRendering::Machine,
        &mut stdout,
        &mut stderr,
    );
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
        CommandError::custom(3, "cleanup failed").unwrap(),
    )];
    let code = render_with_secondary_and_rendering(
        CommandOutcome::Success("done\n".to_string()),
        &secondaries,
        &[],
        PipelineRendering::Machine,
        &mut stdout,
        &mut stderr,
    );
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
fn machine_validated_custom_code_keeps_its_code_after_one_document() {
    // 06.14: custom codes are validated at construction, so the
    // code in the one document is the process status — no
    // post-document collapse and no second stderr line (the #48
    // interim collapse is removed). Out-of-range codes such as the
    // former 300 cannot be constructed; see `output_failures`.
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let code = render_with_secondary_and_rendering(
        CommandOutcome::Failure(CommandError::custom(7, "handler failed").unwrap()),
        &[],
        &[],
        PipelineRendering::Machine,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::from(7));
    assert!(stdout.is_empty());
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"custom\",\
         \"message\":\"handler failed\",\"exit_code\":7},\
         \"secondary_failures\":[],\"diagnostics\":[]}\n"
    );
}

#[test]
fn machine_success_suppresses_folded_diagnostics() {
    // SPEC-16 routing table, machine-success cell (06.13): no error
    // document exists to fold into on success, so diagnostics handed
    // to the pipeline are suppressed — never written to either
    // stream — and the success payload still reaches stdout.
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let diagnostics = [
        MachineDiagnostic::new(MessageLevel::Info, "heads up"),
        MachineDiagnostic::new(MessageLevel::Error, "something else failed"),
    ];
    let code = render_with_secondary_and_rendering(
        CommandOutcome::Success("done\n".to_string()),
        &[],
        &diagnostics,
        PipelineRendering::Machine,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(String::from_utf8(stdout).unwrap(), "done\n");
    assert!(stderr.is_empty());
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
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(String::from_utf8(stdout).unwrap(), "done\n");
    assert!(stderr.is_empty());
}

/// How a [`FailingWriter`] fails (see `output_failures`): immediately
/// on write, after a partial accept, or only on flush.
enum FailMode {
    Immediate(io::ErrorKind),
    Partial { limit: usize },
    Flush(io::ErrorKind),
}

/// A sink failing per the 06.17 matrix, counting attempts so the
/// no-retry rule (D37) is assertable on the stderr role.
struct FailingWriter {
    mode: FailMode,
    received: Vec<u8>,
    write_calls: usize,
    flush_calls: usize,
}

impl FailingWriter {
    fn new(mode: FailMode) -> Self {
        Self {
            mode,
            received: Vec::new(),
            write_calls: 0,
            flush_calls: 0,
        }
    }
}

impl Write for FailingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.write_calls += 1;
        match &self.mode {
            FailMode::Immediate(kind) => Err(io::Error::new(*kind, "sink closed")),
            FailMode::Partial { limit } => {
                let room = limit.saturating_sub(self.received.len());
                if room == 0 {
                    return Err(io::Error::new(ErrorKind::BrokenPipe, "sink closed"));
                }
                let accepted = room.min(buf.len());
                self.received.extend_from_slice(&buf[..accepted]);
                Ok(accepted)
            }
            FailMode::Flush(_) => {
                self.received.extend_from_slice(buf);
                Ok(buf.len())
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flush_calls += 1;
        match &self.mode {
            FailMode::Flush(kind) => Err(io::Error::new(*kind, "sink closed")),
            _ => Ok(()),
        }
    }
}

#[test]
fn machine_stdout_broken_pipe_folds_output_diagnostic_and_maps_141() {
    // 06.17/D36 with 06.13 folding: the success payload never
    // arrived, so the invocation failed to deliver — the document
    // carries `error: null` plus the folded output diagnostic
    // (handler diagnostics fold too, as on any failure), and the
    // process status is the matrix mapping, not a document code.
    let mut stdout = FailingWriter::new(FailMode::Immediate(ErrorKind::BrokenPipe));
    let mut stderr: Vec<u8> = Vec::new();
    let diagnostics = [MachineDiagnostic::new(MessageLevel::Warning, "heads up")];
    let code = render_with_secondary_and_rendering(
        CommandOutcome::Success("payload\n".to_string()),
        &[],
        &diagnostics,
        PipelineRendering::Machine,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::from(141));
    assert!(stdout.received.is_empty());
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "{\"version\":\"1.0.0\",\"error\":null,\
         \"secondary_failures\":[],\
         \"diagnostics\":[{\"level\":\"warning\",\"message\":\"heads up\"},\
         {\"level\":\"error\",\"message\":\"could not write command result to stdout: sink closed\"}]}\n"
    );
}

#[test]
fn machine_stdout_partial_write_folds_partial_diagnostic_and_maps_failure() {
    let mut stdout = FailingWriter::new(FailMode::Partial { limit: 3 });
    let mut stderr: Vec<u8> = Vec::new();
    let code = render_with_secondary_and_rendering(
        CommandOutcome::Success("payload\n".to_string()),
        &[],
        &[],
        PipelineRendering::Machine,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::FAILURE);
    assert_eq!(stdout.received, b"pay");
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "{\"version\":\"1.0.0\",\"error\":null,\
         \"secondary_failures\":[],\
         \"diagnostics\":[{\"level\":\"error\",\"message\":\"could not write command result to stdout: partial write after 3 bytes: sink closed\"}]}\n"
    );
}

#[test]
fn machine_stdout_failure_with_secondaries_folds_everything_and_maps_141() {
    // Success payload plus a finally failure: the stdout class
    // supersedes the secondary status (payload undelivered) while
    // the secondary still folds into the one document.
    let mut stdout = FailingWriter::new(FailMode::Immediate(ErrorKind::BrokenPipe));
    let mut stderr: Vec<u8> = Vec::new();
    let secondaries = [secondary(
        LifecyclePhase::Finally,
        CommandError::custom(7, "cleanup failed").unwrap(),
    )];
    let code = render_with_secondary_and_rendering(
        CommandOutcome::Success("payload\n".to_string()),
        &secondaries,
        &[],
        PipelineRendering::Machine,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::from(141));
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "{\"version\":\"1.0.0\",\"error\":null,\
         \"secondary_failures\":[{\"phase\":\"finally\",\"kind\":\"custom\",\
         \"message\":\"cleanup failed\",\"exit_code\":7}],\
         \"diagnostics\":[{\"level\":\"error\",\"message\":\"could not write command result to stdout: sink closed\"}]}\n"
    );
}

#[test]
fn machine_stderr_failure_keeps_primary_code_without_retry() {
    // D37 in machine rendering: the document write itself fails;
    // the primary code stands and nothing is written twice.
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr = FailingWriter::new(FailMode::Immediate(ErrorKind::BrokenPipe));
    let code = render_with_secondary_and_rendering(
        CommandOutcome::Failure(CommandError::custom(7, "handler failed").unwrap()),
        &[],
        &[],
        PipelineRendering::Machine,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::from(7));
    assert!(stdout.is_empty());
    assert_eq!(stderr.write_calls, 1, "one document attempt, no retry");
}

#[test]
fn machine_stderr_flush_failure_keeps_primary_code() {
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr = FailingWriter::new(FailMode::Flush(ErrorKind::PermissionDenied));
    let code = render_with_secondary_and_rendering(
        CommandOutcome::Failure(CommandError::general("handler failed")),
        &[],
        &[],
        PipelineRendering::Machine,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::FAILURE);
    assert_eq!(stderr.flush_calls, 1);
    assert_eq!(
        String::from_utf8(stderr.received).unwrap(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"general_failure\",\
         \"message\":\"handler failed\",\"exit_code\":1},\
         \"secondary_failures\":[],\"diagnostics\":[]}\n"
    );
}
