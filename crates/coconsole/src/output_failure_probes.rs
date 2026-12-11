//! Scripted-sink probes for the 06.17 output-failure matrix (#27,
//! S1-S3): independent-verification cases derived from the D36/D37
//! matrix rather than the implementation tests — interrupted
//! retries, partial stderr writes, mid-list secondary failures,
//! and supersession edges the enumerated target does not cover.

use std::io::{self, Write};
use std::process::ExitCode;

use coconsole_core::{
    error::CommandError,
    lifecycle::{LifecyclePhase, SecondaryFailure},
    outcome::CommandOutcome,
};

use crate::text_output::{
    PipelineRendering, render_text, render_text_with_secondary, render_with_secondary_and_rendering,
};

fn secondary(phase: LifecyclePhase, error: CommandError) -> SecondaryFailure {
    SecondaryFailure::new(phase, error)
}

/// One scripted step of a [`ScriptedWriter`] call.
#[derive(Clone)]
enum ScriptStep {
    /// Accept up to this many bytes of the offered buffer.
    Accept(usize),
    /// Accept the whole buffer.
    All,
    /// Fail with this error kind.
    Err(io::ErrorKind),
}

/// A sink whose write and flush calls consume their own step
/// scripts (default past the script: accept / flush ok), recording
/// accepted bytes and counting every attempt.
struct ScriptedWriter {
    write_steps: Vec<ScriptStep>,
    flush_steps: Vec<ScriptStep>,
    received: Vec<u8>,
    write_calls: usize,
    flush_calls: usize,
}

impl ScriptedWriter {
    fn new(write_steps: Vec<ScriptStep>, flush_steps: Vec<ScriptStep>) -> Self {
        Self {
            write_steps,
            flush_steps,
            received: Vec::new(),
            write_calls: 0,
            flush_calls: 0,
        }
    }

    fn ok() -> Self {
        Self::new(Vec::new(), Vec::new())
    }
}

fn scripted_error(kind: io::ErrorKind) -> io::Error {
    let message = match kind {
        io::ErrorKind::BrokenPipe => "broken pipe",
        io::ErrorKind::PermissionDenied => "permission denied",
        io::ErrorKind::Interrupted => "interrupted",
        _ => "scripted sink failure",
    };
    io::Error::new(kind, message)
}

impl Write for ScriptedWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.write_calls += 1;
        let step = match self.write_steps.get(self.write_calls - 1) {
            Some(step) => step.clone(),
            None => ScriptStep::All,
        };
        match step {
            ScriptStep::All => {
                self.received.extend_from_slice(buf);
                Ok(buf.len())
            }
            ScriptStep::Accept(limit) => {
                let accepted = limit.min(buf.len());
                self.received.extend_from_slice(&buf[..accepted]);
                Ok(accepted)
            }
            ScriptStep::Err(kind) => Err(scripted_error(kind)),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flush_calls += 1;
        match self.flush_steps.get(self.flush_calls - 1) {
            Some(ScriptStep::Err(kind)) => Err(scripted_error(*kind)),
            _ => Ok(()),
        }
    }
}

#[test]
fn interrupted_stdout_write_is_retried_then_partial_error_is_failure_not_141() {
    // Interrupted is not a failure class: retry in place, then the
    // real error after 2 accepted bytes is a partial write -> 1.
    let mut stdout = ScriptedWriter::new(
        vec![
            ScriptStep::Err(io::ErrorKind::Interrupted),
            ScriptStep::Accept(2),
            ScriptStep::Err(io::ErrorKind::BrokenPipe),
        ],
        vec![],
    );
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(
        CommandOutcome::Success("payload\n".to_string()),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::FAILURE);
    assert_eq!(stdout.received, b"pa");
    assert_eq!(stdout.write_calls, 3);
    assert_eq!(stdout.flush_calls, 0);
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not write command result to stdout: partial write after 2 bytes: broken pipe\n"
    );
}

#[test]
fn stdout_flush_broken_pipe_after_empty_payload_maps_to_141() {
    // Empty success payload: no write happens, the flush is the
    // only operation, and a broken pipe there is the immediate
    // class -> 141.
    let mut stdout = ScriptedWriter::new(vec![], vec![ScriptStep::Err(io::ErrorKind::BrokenPipe)]);
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(
        CommandOutcome::Success(String::new()),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::from(141));
    assert_eq!(stdout.write_calls, 0);
    assert_eq!(stdout.flush_calls, 1);
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not flush command result to stdout: broken pipe\n"
    );
}

#[test]
fn stderr_partial_primary_line_keeps_status_and_skips_secondaries() {
    // D37: stderr accepted 4 bytes of the primary message and then
    // failed; the primary status stands, no secondary line is
    // attempted, and nothing is retried.
    let secondaries = [
        secondary(LifecyclePhase::After, CommandError::general("after boom")),
        secondary(
            LifecyclePhase::Finally,
            CommandError::custom(7, "finally boom").unwrap(),
        ),
    ];
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr = ScriptedWriter::new(
        vec![
            ScriptStep::Accept(4),
            ScriptStep::Err(io::ErrorKind::BrokenPipe),
        ],
        vec![],
    );
    let status = render_text_with_secondary(
        CommandOutcome::Failure(CommandError::invalid_usage("bad flag")),
        &secondaries,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::from(2));
    assert_eq!(stderr.received, b"bad ");
    assert_eq!(
        stderr.write_calls, 2,
        "one partial write, one error, no retry"
    );
    assert_eq!(stderr.flush_calls, 0);
}

#[test]
fn stdout_failure_diagnostic_partial_stderr_keeps_mapped_status() {
    // The stdout class already fixed 141; the diagnostic itself is
    // partially accepted then fails on stderr: status stays 141
    // and the secondary line is never attempted.
    let secondaries = [secondary(
        LifecyclePhase::Finally,
        CommandError::general("finally boom"),
    )];
    let mut stdout = ScriptedWriter::new(vec![ScriptStep::Err(io::ErrorKind::BrokenPipe)], vec![]);
    let mut stderr = ScriptedWriter::new(
        vec![
            ScriptStep::Accept(5),
            ScriptStep::Err(io::ErrorKind::BrokenPipe),
        ],
        vec![],
    );
    let status = render_text_with_secondary(
        CommandOutcome::Success("payload\n".to_string()),
        &secondaries,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::from(141));
    assert_eq!(stderr.received, b"could");
    assert_eq!(stderr.write_calls, 2);
    assert_eq!(stderr.flush_calls, 0);
}

#[test]
fn each_failure_class_has_a_distinct_diagnostic_and_status() {
    let cases = [
        (
            ScriptedWriter::new(vec![ScriptStep::Err(io::ErrorKind::BrokenPipe)], vec![]),
            ExitCode::from(141),
        ),
        (
            ScriptedWriter::new(
                vec![
                    ScriptStep::Accept(3),
                    ScriptStep::Err(io::ErrorKind::BrokenPipe),
                ],
                vec![],
            ),
            ExitCode::FAILURE,
        ),
        (
            ScriptedWriter::new(vec![ScriptStep::Accept(0)], vec![]),
            ExitCode::FAILURE,
        ),
        (
            ScriptedWriter::new(vec![], vec![ScriptStep::Err(io::ErrorKind::BrokenPipe)]),
            ExitCode::from(141),
        ),
        (
            ScriptedWriter::new(
                vec![],
                vec![ScriptStep::Err(io::ErrorKind::PermissionDenied)],
            ),
            ExitCode::FAILURE,
        ),
    ];
    let mut lines = Vec::new();
    for (mut stdout, expected) in cases {
        let mut stderr: Vec<u8> = Vec::new();
        let status = render_text(
            CommandOutcome::Success("payload\n".to_string()),
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(status, expected);
        lines.push(String::from_utf8(stderr).unwrap());
    }
    for i in 0..lines.len() {
        for j in (i + 1)..lines.len() {
            assert_ne!(
                lines[i], lines[j],
                "failure classes {i} and {j} must have distinct diagnostics"
            );
        }
    }
    assert!(lines[2].contains("writer wrote zero bytes"), "{}", lines[2]);
}

#[test]
fn machine_document_stderr_partial_write_keeps_status_without_retry() {
    let mut stdout = ScriptedWriter::ok();
    let mut stderr = ScriptedWriter::new(
        vec![
            ScriptStep::Accept(10),
            ScriptStep::Err(io::ErrorKind::BrokenPipe),
        ],
        vec![],
    );
    let status = render_with_secondary_and_rendering(
        CommandOutcome::Failure(CommandError::general("boom")),
        &[],
        &[],
        PipelineRendering::Machine,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::FAILURE);
    assert_eq!(stdout.write_calls, 0);
    assert_eq!(stderr.received, b"{\"version\"");
    assert_eq!(stderr.write_calls, 2, "one document attempt, no retry");
    assert_eq!(stderr.flush_calls, 0);
}

#[test]
fn machine_explicit_exit_with_secondary_never_touches_stdout() {
    // No stdout payload exists for ExplicitExit: even a broken
    // stdout sink is never written, and the first secondary fixes
    // the status through the document.
    let secondaries = [secondary(
        LifecyclePhase::Finally,
        CommandError::custom(3, "cleanup failed").unwrap(),
    )];
    let mut stdout = ScriptedWriter::new(vec![ScriptStep::Err(io::ErrorKind::BrokenPipe)], vec![]);
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_with_secondary_and_rendering(
        CommandOutcome::ExplicitExit(ExitCode::from(7)),
        &secondaries,
        &[],
        PipelineRendering::Machine,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::from(3));
    assert_eq!(stdout.write_calls, 0);
    assert_eq!(stdout.flush_calls, 0);
    let document = String::from_utf8(stderr).unwrap();
    assert!(
        document.starts_with("{\"version\":\"1.0.0\",\"error\":null"),
        "{document}"
    );
    assert!(!document.contains("could not"), "{document}");
}

#[test]
fn text_secondary_line_failure_midway_stops_later_lines_and_keeps_first_code() {
    let secondaries = [
        secondary(LifecyclePhase::After, CommandError::general("first boom")),
        secondary(
            LifecyclePhase::Before,
            CommandError::custom(7, "second boom").unwrap(),
        ),
        secondary(LifecyclePhase::Finally, CommandError::general("third boom")),
    ];
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr = ScriptedWriter::new(
        vec![
            ScriptStep::All,
            ScriptStep::Accept(3),
            ScriptStep::Err(io::ErrorKind::BrokenPipe),
        ],
        vec![],
    );
    let status = render_text_with_secondary(
        CommandOutcome::Success("ok\n".to_string()),
        &secondaries,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(
        status,
        ExitCode::FAILURE,
        "intended status is the first secondary (1)"
    );
    assert_eq!(stderr.write_calls, 3);
    assert_eq!(stderr.flush_calls, 1, "only the first line was flushed");
    let received = String::from_utf8_lossy(&stderr.received);
    assert!(
        received.starts_with("after hook failure: first boom\nbef"),
        "{received}"
    );
    assert!(!received.contains("third boom"), "{received}");
}

#[test]
fn text_stdout_partial_write_supersedes_secondary_custom_code() {
    let secondaries = [secondary(
        LifecyclePhase::Finally,
        CommandError::custom(7, "cleanup failed").unwrap(),
    )];
    let mut stdout = ScriptedWriter::new(
        vec![
            ScriptStep::Accept(3),
            ScriptStep::Err(io::ErrorKind::BrokenPipe),
        ],
        vec![],
    );
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text_with_secondary(
        CommandOutcome::Success("payload\n".to_string()),
        &secondaries,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(
        status,
        ExitCode::FAILURE,
        "a stdout failure supersedes the secondary code 7"
    );
    let err = String::from_utf8(stderr).unwrap();
    assert!(
        err.starts_with("could not write command result to stdout: partial write after 3 bytes"),
        "{err}"
    );
    assert!(
        err.contains("finally hook failure: cleanup failed"),
        "{err}"
    );
}

#[test]
fn text_primary_failure_never_writes_stdout() {
    let mut stdout = ScriptedWriter::new(vec![ScriptStep::Err(io::ErrorKind::BrokenPipe)], vec![]);
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(
        CommandOutcome::Failure(CommandError::custom(7, "boom").unwrap()),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::from(7));
    assert_eq!(stdout.write_calls, 0);
    assert_eq!(stdout.flush_calls, 0);
    assert_eq!(String::from_utf8(stderr).unwrap(), "boom\n");
}

#[test]
fn framework_writes_flush_after_each_write() {
    let secondaries = [
        secondary(LifecyclePhase::After, CommandError::general("one")),
        secondary(LifecyclePhase::Finally, CommandError::general("two")),
    ];
    let mut stdout = ScriptedWriter::ok();
    let mut stderr = ScriptedWriter::ok();
    let status = render_text_with_secondary(
        CommandOutcome::Success("ok\n".to_string()),
        &secondaries,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::FAILURE);
    assert_eq!(stdout.write_calls, 1);
    assert_eq!(stdout.flush_calls, 1);
    assert_eq!(stderr.write_calls, 2);
    assert_eq!(stderr.flush_calls, 2, "each framework write flushes");
}

#[test]
fn interrupted_flush_is_retried_then_success_delivers() {
    let mut stdout = ScriptedWriter::new(vec![], vec![ScriptStep::Err(io::ErrorKind::Interrupted)]);
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(
        CommandOutcome::Success("payload\n".to_string()),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::SUCCESS);
    assert_eq!(stdout.received, b"payload\n");
    assert_eq!(stdout.flush_calls, 2, "interrupted flush, then the retry");
    assert!(stderr.is_empty());
}

#[test]
fn interrupted_flush_then_broken_pipe_is_the_flush_class() {
    let mut stdout = ScriptedWriter::new(
        vec![],
        vec![
            ScriptStep::Err(io::ErrorKind::Interrupted),
            ScriptStep::Err(io::ErrorKind::BrokenPipe),
        ],
    );
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(
        CommandOutcome::Success("payload\n".to_string()),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::from(141));
    assert_eq!(stdout.flush_calls, 2);
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not flush command result to stdout: broken pipe\n"
    );
}

#[test]
fn machine_document_stderr_flush_failure_keeps_status() {
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr = ScriptedWriter::new(vec![], vec![ScriptStep::Err(io::ErrorKind::BrokenPipe)]);
    let status = render_with_secondary_and_rendering(
        CommandOutcome::Failure(CommandError::general("boom")),
        &[],
        &[],
        PipelineRendering::Machine,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::FAILURE);
    assert_eq!(stderr.write_calls, 1);
    assert_eq!(stderr.flush_calls, 1, "one flush attempt, no retry");
}
