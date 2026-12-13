//! Scripted-sink probes for the 06.17 output-failure matrix (#27,
//! S1-S3): independent-verification cases derived from the D36/D37
//! matrix rather than the implementation tests — interrupted
//! retries, partial stderr writes, mid-list secondary failures,
//! and supersession edges the enumerated target does not cover.

use std::io;
use std::process::ExitCode;

use coconsole_test_support::{ScriptStep, ScriptedWriter};

use crate::core_contracts::error::CommandError;
use crate::core_contracts::lifecycle::LifecyclePhase;
use crate::core_contracts::outcome::CommandOutcome;
use crate::output::{
    PipelineRendering, render_text, render_text_with_secondary, render_with_secondary_and_rendering,
};

use super::secondary;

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
    assert_eq!(stdout.received(), b"pa");
    assert_eq!(stdout.write_calls(), 3);
    assert_eq!(stdout.flush_calls(), 0);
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
    assert_eq!(stdout.write_calls(), 0);
    assert_eq!(stdout.flush_calls(), 1);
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
    assert_eq!(stderr.received(), b"bad ");
    assert_eq!(
        stderr.write_calls(),
        2,
        "one partial write, one error, no retry"
    );
    assert_eq!(stderr.flush_calls(), 0);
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
    assert_eq!(stderr.received(), b"could");
    assert_eq!(stderr.write_calls(), 2);
    assert_eq!(stderr.flush_calls(), 0);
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
    assert_eq!(stdout.write_calls(), 0);
    assert_eq!(stderr.received(), b"{\"version\"");
    assert_eq!(stderr.write_calls(), 2, "one document attempt, no retry");
    assert_eq!(stderr.flush_calls(), 0);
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
    assert_eq!(stdout.write_calls(), 0);
    assert_eq!(stdout.flush_calls(), 0);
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
    // Secondary lines stream in segments (phase, separator,
    // message, terminator): the first line takes four accepted
    // writes and flushes; the second line's phase label is
    // partially accepted before the pipe breaks.
    let mut stderr = ScriptedWriter::new(
        vec![
            ScriptStep::All,
            ScriptStep::All,
            ScriptStep::All,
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
    assert_eq!(stderr.write_calls(), 6);
    assert_eq!(stderr.flush_calls(), 1, "only the first line was flushed");
    let received_bytes = stderr.received();
    let received = String::from_utf8_lossy(&received_bytes);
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
fn interrupted_flush_is_retried_then_success_delivers() {
    let mut stdout = ScriptedWriter::new(vec![], vec![ScriptStep::Err(io::ErrorKind::Interrupted)]);
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(
        CommandOutcome::Success("payload\n".to_string()),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::SUCCESS);
    assert_eq!(stdout.received(), b"payload\n");
    assert_eq!(stdout.flush_calls(), 2, "interrupted flush, then the retry");
    assert!(stderr.is_empty());
}

#[test]
fn stderr_interrupted_is_terminal_and_keeps_primary_status() {
    // No-retry on stderr includes Interrupted: the primary line
    // attempt fails, secondaries are never written, and the
    // primary code stands.
    let secondaries = [secondary(
        LifecyclePhase::Finally,
        CommandError::general("finally boom"),
    )];
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr = ScriptedWriter::new(vec![ScriptStep::Err(io::ErrorKind::Interrupted)], vec![]);
    let status = render_text_with_secondary(
        CommandOutcome::Failure(CommandError::invalid_usage("bad flag")),
        &secondaries,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::from(2));
    assert_eq!(stderr.write_calls(), 1, "one attempt, no retry");
    assert!(stderr.received().is_empty());
}

#[test]
fn partial_write_after_one_byte_uses_singular_diagnostic() {
    // The diagnostic wording is part of the class contract: one
    // accepted byte reads "1 byte", not "1 bytes".
    let mut stdout = ScriptedWriter::new(
        vec![
            ScriptStep::Accept(1),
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
    assert_eq!(stdout.received(), b"p");
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not write command result to stdout: partial write after 1 byte: broken pipe\n"
    );
}

#[test]
fn unlisted_error_kind_names_scripted_sink_failure_in_diagnostic() {
    // The shared double names kinds it does not special-case with
    // one fixed message, so every suite asserting diagnostics sees
    // deterministic text for any kind.
    let mut stdout = ScriptedWriter::new(vec![ScriptStep::Err(io::ErrorKind::InvalidData)], vec![]);
    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(
        CommandOutcome::Success("payload\n".to_string()),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(status, ExitCode::FAILURE);
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not write command result to stdout: scripted sink failure\n"
    );
}
