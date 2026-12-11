//! Pipeline machine-rendering pins (#22 / 06.12, ADR-28 proposal).
//!
//! Split out of `text_output` tests following the
//! `secondary_failure_reporting_tests` precedent: these cases pin the
//! machine branch of the single pipeline without growing that file.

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
fn machine_out_of_range_custom_code_collapses_to_failure_after_one_document() {
    // Kodus high finding on PR #48: CommandError::custom accepts
    // codes above 255 today (range validation is 06.14 work), so
    // the machine branch must not propagate the portable-code
    // rejection as an io error — the process caller would render
    // it as a second plain-text line on stderr, after the one
    // document. The out-of-range code collapses to general
    // failure after the document, exactly as the captured path
    // already resolves an Err to FAILURE.
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let code = render_with_secondary_and_rendering(
        CommandOutcome::Failure(CommandError::custom(300, "handler failed")),
        &[],
        &[],
        PipelineRendering::Machine,
        &mut stdout,
        &mut stderr,
    )
    .unwrap();
    assert_eq!(code, ExitCode::FAILURE);
    assert!(stdout.is_empty());
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"custom\",\
         \"message\":\"handler failed\",\"exit_code\":300},\
         \"secondary_failures\":[],\"diagnostics\":[]}\n"
    );

    // The same collapse applies when the first secondary (no
    // primary failure) carries the out-of-range code.
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let secondaries = [secondary(
        LifecyclePhase::Finally,
        CommandError::custom(300, "cleanup failed"),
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
    assert_eq!(code, ExitCode::FAILURE);
    assert_eq!(String::from_utf8(stdout).unwrap(), "done\n");
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "{\"version\":\"1.0.0\",\"error\":null,\
         \"secondary_failures\":[{\"phase\":\"finally\",\"kind\":\"custom\",\
         \"message\":\"cleanup failed\",\"exit_code\":300}],\
         \"diagnostics\":[]}\n"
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
    )
    .unwrap();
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
    )
    .unwrap();
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(String::from_utf8(stdout).unwrap(), "done\n");
    assert!(stderr.is_empty());
}
