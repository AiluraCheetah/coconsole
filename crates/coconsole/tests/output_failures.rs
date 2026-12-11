//! Slice D exit-status matrix (#24 / 06.14, decisions D24-D26).
//!
//! Enumerated cases owned by 06.14:
//! - custom codes are validated at construction against the
//!   per-platform range (Unix `3..=127`; Windows `3..=255` excluding
//!   `141`); codes `0`/`1`/`2` and the platform signal reserves
//!   (Unix `128+n`; Windows `141`) are rejected with
//!   [`InvalidCustomCode`];
//! - standard meanings are unchanged (`general` -> 1,
//!   `invalid_usage` -> 2) in the machine truth table;
//! - a validated custom code keeps its value in the machine error
//!   document;
//! - a native `ExitCode` return reduces to binary success/failure
//!   (status 0 on `SUCCESS`, status 1 otherwise) in both text and
//!   machine rendering (D25), while a validated `custom` failure
//!   keeps its code.
//!
//! Broken-pipe, partial-write, and flush-failure classes are owned
//! by 06.17 (#27, decisions D36/D37) and asserted below per stream:
//! an immediate stdout broken pipe (write or flush) maps to 141,
//! a partial stdout write and every other stdout write/flush
//! failure map to failure (1), and each class carries a distinct
//! diagnostic line on stderr — where stderr itself accepts the
//! write. A stderr failure is never retried and the primary
//! status stands. Machine-mode folding of the same diagnostics
//! into the versioned document is pinned in `machine_output` and
//! the pipeline unit tests. Machine stderr stays the single
//! ADR-28 document for every `CommandError` failure row:
//! construction validation makes an out-of-range custom code
//! unrepresentable through `custom`, so no second stderr line
//! and no post-document collapse can occur there either; output
//! failures are not `CommandError`s and never enter that mapping.

use std::io::{self, ErrorKind, Write};
use std::process::ExitCode;

use coconsole::__internal::{CommandOutcome, normalize_native_return, render_text};
use coconsole::{CommandError, InvalidCustomCode, MachineErrorDocument};

/// Codes that must construct on the host platform and keep their
/// value as the failure's exit code.
#[cfg(not(windows))]
const HOST_VALID: [u16; 4] = [3, 7, 42, 127];

#[cfg(windows)]
const HOST_VALID: [u16; 5] = [3, 7, 42, 140, 255];

/// Codes that must be rejected at construction on the host
/// platform: the standard meanings `0`/`1`/`2`, the platform
/// signal reserves, and everything above the platform maximum.
#[cfg(not(windows))]
const HOST_INVALID: [u16; 8] = [0, 1, 2, 128, 141, 255, 256, u16::MAX];

#[cfg(windows)]
const HOST_INVALID: [u16; 6] = [0, 1, 2, 141, 256, u16::MAX];

#[test]
fn valid_custom_codes_construct_and_keep_their_value() {
    for code in HOST_VALID {
        let error = CommandError::custom(code, "policy rejected")
            .unwrap_or_else(|invalid| panic!("custom({code}) must construct: {invalid}"));
        assert_eq!(error.exit_code(), code, "custom({code})");
    }
}

#[test]
fn invalid_custom_codes_are_rejected_at_construction_with_the_code() {
    for code in HOST_INVALID {
        let invalid = CommandError::custom(code, "policy rejected")
            .expect_err(&format!("custom({code}) must be rejected at construction"));
        assert_eq!(invalid.code(), code, "custom({code})");
        assert_eq!(
            invalid.to_string(),
            format!("invalid custom exit code: {code}"),
            "custom({code})"
        );
        let _: &dyn std::error::Error = &invalid;
    }
    // The rejection is the typed error, matchable by name.
    assert!(matches!(
        CommandError::custom(1, "clash"),
        Err(InvalidCustomCode { .. })
    ));
}

#[test]
fn native_exit_code_reduces_to_binary_in_text_rendering() {
    // D25: a native ExitCode return yields 0 on SUCCESS and 1 for
    // any non-zero code; a validated custom failure keeps its code.
    let render = |outcome| {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = render_text(outcome, &mut out, &mut err);
        (status, out, err)
    };
    assert_eq!(
        render(normalize_native_return(Box::new(ExitCode::SUCCESS))),
        (ExitCode::SUCCESS, Vec::new(), Vec::new())
    );
    assert_eq!(
        render(normalize_native_return(Box::new(ExitCode::from(7)))),
        (ExitCode::FAILURE, Vec::new(), Vec::new())
    );
    let custom = CommandError::custom(7, "policy rejected").unwrap();
    assert_eq!(
        render(coconsole::__internal::CommandOutcome::Failure(custom)),
        (ExitCode::from(7), Vec::new(), b"policy rejected\n".to_vec())
    );
}

#[test]
fn standard_codes_keep_their_meanings() {
    assert_eq!(CommandError::general("boom").exit_code(), 1);
    assert_eq!(CommandError::invalid_usage("bad flag").exit_code(), 2);
}

#[test]
fn machine_document_rows_for_standard_and_custom_codes() {
    let general = MachineErrorDocument::new(Some(&CommandError::general("boom")), &[], &[]);
    assert_eq!(
        general.render_json(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"general_failure\",\
         \"message\":\"boom\",\"exit_code\":1},\
         \"secondary_failures\":[],\"diagnostics\":[]}"
    );

    let usage = MachineErrorDocument::new(Some(&CommandError::invalid_usage("bad flag")), &[], &[]);
    assert_eq!(
        usage.render_json(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"invalid_usage\",\
         \"message\":\"bad flag\",\"exit_code\":2},\
         \"secondary_failures\":[],\"diagnostics\":[]}"
    );

    let custom = CommandError::custom(7, "policy rejected").expect("7 is valid everywhere");
    let document = MachineErrorDocument::new(Some(&custom), &[], &[]);
    assert_eq!(
        document.render_json(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"custom\",\
         \"message\":\"policy rejected\",\"exit_code\":7},\
         \"secondary_failures\":[],\"diagnostics\":[]}"
    );
}

/// How a [`FailingWriter`] fails: immediately on write, after a
/// partial accept, by accepting zero bytes, or only on flush.
enum FailMode {
    Immediate(io::ErrorKind),
    Partial { limit: usize, kind: io::ErrorKind },
    Zero,
    Flush(io::ErrorKind),
}

/// A sink that fails the way the 06.17 matrix enumerates, counts
/// every write/flush attempt (so no-retry is assertable), and
/// records the bytes it accepted before failing.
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

    fn failing(kind: io::ErrorKind) -> Self {
        Self::new(FailMode::Immediate(kind))
    }
}

impl Write for FailingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.write_calls += 1;
        match &self.mode {
            FailMode::Immediate(kind) => Err(io::Error::new(*kind, "sink closed")),
            FailMode::Partial { limit, kind } => {
                let room = limit.saturating_sub(self.received.len());
                if room == 0 {
                    return Err(io::Error::new(*kind, "sink closed"));
                }
                let accepted = room.min(buf.len());
                self.received.extend_from_slice(&buf[..accepted]);
                Ok(accepted)
            }
            FailMode::Zero => Ok(0),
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

fn success_payload() -> CommandOutcome<String> {
    CommandOutcome::Success("payload\n".to_string())
}

#[test]
fn stdout_immediate_broken_pipe_maps_to_141_with_write_diagnostic() {
    // D36: no byte was accepted and the pipe is gone — the shell
    // SIGPIPE convention, distinct from every other stdout class.
    let mut stdout = FailingWriter::failing(ErrorKind::BrokenPipe);
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(success_payload(), &mut stdout, &mut stderr);
    assert_eq!(status, ExitCode::from(141));
    assert!(stdout.received.is_empty());
    assert_eq!(stdout.flush_calls, 0, "a failed write never reaches flush");
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not write command result to stdout: sink closed\n"
    );
}

#[test]
fn stdout_partial_write_maps_to_failure_and_accepted_bytes_stand() {
    // Experiment 01-09: bytes already accepted cannot be retracted;
    // the class is partial write (failure 1) even when the terminal
    // error kind is BrokenPipe, and the diagnostic says so.
    let mut stdout = FailingWriter::new(FailMode::Partial {
        limit: 3,
        kind: ErrorKind::BrokenPipe,
    });
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(success_payload(), &mut stdout, &mut stderr);
    assert_eq!(status, ExitCode::FAILURE);
    assert_eq!(stdout.received, b"pay");
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not write command result to stdout: partial write after 3 bytes: sink closed\n"
    );
}

#[test]
fn stdout_write_zero_maps_to_failure_with_write_diagnostic() {
    let mut stdout = FailingWriter::new(FailMode::Zero);
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(success_payload(), &mut stdout, &mut stderr);
    assert_eq!(status, ExitCode::FAILURE);
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not write command result to stdout: writer wrote zero bytes\n"
    );
}

#[test]
fn stdout_other_write_failure_maps_to_failure_with_write_diagnostic() {
    let mut stdout = FailingWriter::failing(ErrorKind::PermissionDenied);
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(success_payload(), &mut stdout, &mut stderr);
    assert_eq!(status, ExitCode::FAILURE);
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not write command result to stdout: sink closed\n"
    );
}

#[test]
fn stdout_flush_failure_maps_to_failure_with_flush_diagnostic() {
    // The payload was accepted into the sink buffer but never
    // delivered: flush is its own class with its own diagnostic.
    let mut stdout = FailingWriter::new(FailMode::Flush(ErrorKind::PermissionDenied));
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(success_payload(), &mut stdout, &mut stderr);
    assert_eq!(status, ExitCode::FAILURE);
    assert_eq!(stdout.received, b"payload\n");
    assert_eq!(stdout.flush_calls, 1);
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not flush command result to stdout: sink closed\n"
    );
}

#[test]
fn stdout_flush_broken_pipe_maps_to_141_with_flush_diagnostic() {
    let mut stdout = FailingWriter::new(FailMode::Flush(ErrorKind::BrokenPipe));
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(success_payload(), &mut stdout, &mut stderr);
    assert_eq!(status, ExitCode::from(141));
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not flush command result to stdout: sink closed\n"
    );
}

#[test]
fn stderr_write_failure_keeps_primary_status_without_retry() {
    // D37: the diagnostic stream itself failed; the primary
    // status stands and no further write is attempted.
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr = FailingWriter::failing(ErrorKind::BrokenPipe);
    let status = render_text(
        CommandOutcome::Failure(CommandError::invalid_usage("bad flag")),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::from(2));
    assert!(stdout.is_empty());
    assert_eq!(stderr.write_calls, 1, "one attempt, no retry");
    assert_eq!(stderr.flush_calls, 0);
}

#[test]
fn stderr_flush_failure_keeps_primary_status() {
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr = FailingWriter::new(FailMode::Flush(ErrorKind::PermissionDenied));
    let status = render_text(
        CommandOutcome::Failure(CommandError::invalid_usage("bad flag")),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::from(2));
    assert_eq!(stderr.received, b"bad flag\n");
    assert_eq!(stderr.flush_calls, 1);
}

#[test]
fn stderr_failure_while_reporting_stdout_failure_keeps_mapped_status() {
    // The stdout class already fixed the status; the diagnostic
    // attempt failing on stderr changes nothing and is not retried.
    let mut stdout = FailingWriter::failing(ErrorKind::BrokenPipe);
    let mut stderr = FailingWriter::failing(ErrorKind::PermissionDenied);
    let status = render_text(success_payload(), &mut stdout, &mut stderr);
    assert_eq!(status, ExitCode::from(141));
    assert_eq!(stderr.write_calls, 1, "one diagnostic attempt, no retry");
}
