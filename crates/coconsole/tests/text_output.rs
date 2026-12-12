//! Native text payload, diagnostic streams, and process status are independent.

mod common;
use std::io::{self, ErrorKind};
use std::process::ExitCode;

use crate::common::{CommandOutcome, normalize_native_return, render_text};
use coconsole::{CommandError, InvalidCustomCode};
use coconsole_test_support::{ScriptStep, ScriptedWriter};

fn render(outcome: CommandOutcome<String>) -> (ExitCode, Vec<u8>, Vec<u8>) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = render_text(outcome, &mut out, &mut err);
    (status, out, err)
}

#[test]
fn native_strings_are_newline_terminated_once_and_unit_or_status_stay_silent() {
    type AppResult = Result<String, CommandError>;

    // Native aliases use their Rust identity; no result envelope. A String
    // return is newline-terminated exactly once: interior bytes are
    // verbatim, an existing terminator is never doubled, and an empty
    // String stays silent like ().
    let returned: AppResult = Ok("hello\nworld".into());
    assert_eq!(
        render(normalize_native_return(Box::new(returned))),
        (ExitCode::SUCCESS, b"hello\nworld\n".to_vec(), Vec::new())
    );
    assert_eq!(
        render(normalize_native_return(Box::new(
            "Hello, World!".to_owned()
        ))),
        (ExitCode::SUCCESS, b"Hello, World!\n".to_vec(), Vec::new())
    );
    assert_eq!(
        render(normalize_native_return(Box::new("plain\n".to_owned()))),
        (ExitCode::SUCCESS, b"plain\n".to_vec(), Vec::new())
    );
    assert_eq!(
        render(normalize_native_return(Box::new(String::new()))),
        (ExitCode::SUCCESS, Vec::new(), Vec::new())
    );
    // An already-terminated payload is never collapsed or doubled.
    assert_eq!(
        render(normalize_native_return(Box::new("x\n\n".to_owned()))),
        (ExitCode::SUCCESS, b"x\n\n".to_vec(), Vec::new())
    );
    assert_eq!(
        render(normalize_native_return(Box::new(()))),
        (ExitCode::SUCCESS, Vec::new(), Vec::new())
    );
    // D25 (06.14): native ExitCode returns reduce to binary
    // success/failure; nonzero codes become FAILURE, not their value.
    assert_eq!(
        render(normalize_native_return(Box::new(ExitCode::from(8)))),
        (ExitCode::FAILURE, Vec::new(), Vec::new())
    );
    let returned = Ok::<_, CommandError>(ExitCode::from(9));
    assert_eq!(
        render(normalize_native_return(Box::new(returned))),
        (ExitCode::FAILURE, Vec::new(), Vec::new())
    );
    assert_eq!(
        render(normalize_native_return(Box::new(ExitCode::SUCCESS))),
        (ExitCode::SUCCESS, Vec::new(), Vec::new())
    );
}

#[test]
fn help_or_version_text_is_success_and_never_writes_stderr() {
    // The display fast path already includes its own formatting and is
    // written verbatim: the native String policy never touches it.
    assert_eq!(
        render(CommandOutcome::Success("tool 1.0\n".into())),
        (ExitCode::SUCCESS, b"tool 1.0\n".to_vec(), Vec::new())
    );
    assert_eq!(
        render(CommandOutcome::Success("no trailing newline".into())),
        (
            ExitCode::SUCCESS,
            b"no trailing newline".to_vec(),
            Vec::new()
        )
    );
}

#[test]
fn classified_failures_and_unsupported_returns_use_only_stderr() {
    for (code, failure, message) in [
        (1, CommandError::general("failed"), "failed\n"),
        (
            2,
            CommandError::invalid_usage("bad argument\n"),
            "bad argument\n",
        ),
        (
            23,
            CommandError::custom(23, "rejected").unwrap(),
            "rejected\n",
        ),
    ] {
        let returned: Result<(), CommandError> = Err(failure);
        assert_eq!(
            render(normalize_native_return(Box::new(returned))),
            (
                ExitCode::from(code),
                Vec::new(),
                message.as_bytes().to_vec()
            )
        );
    }
    let (status, out, err) = render(normalize_native_return(Box::new(17_u16)));
    assert_eq!(status, ExitCode::FAILURE);
    assert!(out.is_empty());
    assert!(
        String::from_utf8(err)
            .unwrap()
            .contains("unsupported handler return")
    );
}

#[test]
fn write_failures_are_not_silently_reported_as_success() {
    // 06.17: a zero-accept stdout maps to failure (1) with its
    // diagnostic attempted on stderr — never to success, and the
    // mapped status is returned instead of an `io` error (the
    // diagnostic sink here discards it).
    let mut closed = &mut [][..];
    let outcome = CommandOutcome::Success("value".into());
    let status = render_text(outcome, &mut closed, &mut io::sink());
    assert_eq!(status, ExitCode::FAILURE);
}

// Slice D exit-status rows (06.14 construction, 06.17 output
// failure classes): the integration-level half of the matrix.
// Mechanism-level rows live in the `output` unit tests and
// `output/tests/probes.rs`; construction ranges are unit-proven
// for both platform rules in `coconsole-core` and exercised
// through the public constructor here on the host platform.

fn success_payload() -> CommandOutcome<String> {
    CommandOutcome::Success("payload\n".to_string())
}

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
fn stdout_immediate_broken_pipe_maps_to_141_with_write_diagnostic() {
    // D36: no byte was accepted and the pipe is gone — the shell
    // SIGPIPE convention, distinct from every other stdout class.
    let mut stdout = ScriptedWriter::new(vec![ScriptStep::Err(ErrorKind::BrokenPipe)], vec![]);
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(success_payload(), &mut stdout, &mut stderr);
    assert_eq!(status, ExitCode::from(141));
    assert!(stdout.received().is_empty());
    assert_eq!(
        stdout.flush_calls(),
        0,
        "a failed write never reaches flush"
    );
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not write command result to stdout: broken pipe\n"
    );
}
#[test]
fn stdout_partial_write_maps_to_failure_and_accepted_bytes_stand() {
    // Experiment 01-09: bytes already accepted cannot be retracted;
    // the class is partial write (failure 1) even when the terminal
    // error kind is BrokenPipe, and the diagnostic says so.
    let mut stdout = ScriptedWriter::new(
        vec![
            ScriptStep::Accept(3),
            ScriptStep::Err(ErrorKind::BrokenPipe),
        ],
        vec![],
    );
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(success_payload(), &mut stdout, &mut stderr);
    assert_eq!(status, ExitCode::FAILURE);
    assert_eq!(stdout.received(), b"pay");
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not write command result to stdout: partial write after 3 bytes: broken pipe\n"
    );
}
#[test]
fn stdout_write_zero_maps_to_failure_with_write_diagnostic() {
    let mut stdout = ScriptedWriter::new(vec![ScriptStep::Accept(0)], vec![]);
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
    let mut stdout =
        ScriptedWriter::new(vec![ScriptStep::Err(ErrorKind::PermissionDenied)], vec![]);
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(success_payload(), &mut stdout, &mut stderr);
    assert_eq!(status, ExitCode::FAILURE);
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not write command result to stdout: permission denied\n"
    );
}
#[test]
fn stdout_flush_failure_maps_to_failure_with_flush_diagnostic() {
    // The payload was accepted into the sink buffer but never
    // delivered: flush is its own class with its own diagnostic.
    let mut stdout =
        ScriptedWriter::new(vec![], vec![ScriptStep::Err(ErrorKind::PermissionDenied)]);
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(success_payload(), &mut stdout, &mut stderr);
    assert_eq!(status, ExitCode::FAILURE);
    assert_eq!(stdout.received(), b"payload\n");
    assert_eq!(stdout.flush_calls(), 1);
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not flush command result to stdout: permission denied\n"
    );
}
#[test]
fn stdout_flush_broken_pipe_maps_to_141_with_flush_diagnostic() {
    let mut stdout = ScriptedWriter::new(vec![], vec![ScriptStep::Err(ErrorKind::BrokenPipe)]);
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(success_payload(), &mut stdout, &mut stderr);
    assert_eq!(status, ExitCode::from(141));
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not flush command result to stdout: broken pipe\n"
    );
}
#[test]
fn stderr_write_failure_keeps_primary_status_without_retry() {
    // D37: the diagnostic stream itself failed; the primary
    // status stands and no further write is attempted.
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr = ScriptedWriter::new(vec![ScriptStep::Err(ErrorKind::BrokenPipe)], vec![]);
    let status = render_text(
        CommandOutcome::Failure(CommandError::invalid_usage("bad flag")),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::from(2));
    assert!(stdout.is_empty());
    assert_eq!(stderr.write_calls(), 1, "one attempt, no retry");
    assert_eq!(stderr.flush_calls(), 0);
}
#[test]
fn stderr_flush_failure_keeps_primary_status() {
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr =
        ScriptedWriter::new(vec![], vec![ScriptStep::Err(ErrorKind::PermissionDenied)]);
    let status = render_text(
        CommandOutcome::Failure(CommandError::invalid_usage("bad flag")),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::from(2));
    assert_eq!(stderr.received(), b"bad flag\n");
    assert_eq!(stderr.flush_calls(), 1);
}
#[test]
fn stderr_failure_while_reporting_stdout_failure_keeps_mapped_status() {
    // The stdout class already fixed the status; the diagnostic
    // attempt failing on stderr changes nothing and is not retried.
    let mut stdout = ScriptedWriter::new(vec![ScriptStep::Err(ErrorKind::BrokenPipe)], vec![]);
    let mut stderr =
        ScriptedWriter::new(vec![ScriptStep::Err(ErrorKind::PermissionDenied)], vec![]);
    let status = render_text(success_payload(), &mut stdout, &mut stderr);
    assert_eq!(status, ExitCode::from(141));
    assert_eq!(stderr.write_calls(), 1, "one diagnostic attempt, no retry");
}
#[test]
fn real_closed_pipe_broken_pipe_maps_to_141() {
    use std::process::{Command, Stdio};

    let mut child = Command::new("sh")
        .arg("-c")
        .arg("exit 0")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn sh");
    let mut pipe = child.stdin.take().expect("piped stdin");
    assert!(child.wait().expect("wait for sh").success());

    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(success_payload(), &mut pipe, &mut stderr);
    assert_eq!(
        status,
        ExitCode::from(141),
        "stderr: {}",
        String::from_utf8_lossy(&stderr)
    );
    let line = String::from_utf8(stderr).unwrap();
    assert!(
        line.starts_with("could not write command result to stdout: "),
        "{line}"
    );
    assert!(
        line.contains("Broken pipe") || line.contains("broken pipe"),
        "{line}"
    );
}
