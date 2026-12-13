use super::mode::PipelineRendering;
use super::*;
use crate::console::MessageLevel;
use crate::core_contracts::error::CommandError;
use crate::core_contracts::lifecycle::LifecyclePhase;
use crate::core_contracts::outcome::{CommandOutcome, SecondaryFailure};
use crate::execution::SyncOutcome;
use crate::machine_error::MachineDiagnostic;
use coconsole_test_support::{ScriptStep, ScriptedWriter};
use std::any::Any;
use std::io;
use std::process::ExitCode;

mod probes;

#[test]
fn write_process_result_full_reduces_nonzero_native_exit_code_to_failure() {
    // A native ExitCode return reduces to binary success/failure in
    // the status mapping; SUCCESS stays SUCCESS.
    let returned = SyncOutcome::Returned(Box::new(ExitCode::from(3)) as Box<dyn Any>);
    assert_eq!(
        write_process_result_full_with_rendering(Ok(returned), &[], &[], PipelineRendering::Text),
        ExitCode::FAILURE
    );
    let returned = SyncOutcome::Returned(Box::new(ExitCode::SUCCESS) as Box<dyn Any>);
    assert_eq!(
        write_process_result_full_with_rendering(Ok(returned), &[], &[], PipelineRendering::Text),
        ExitCode::SUCCESS
    );

    let shown = SyncOutcome::Display(String::new());
    assert_eq!(
        write_process_result_full_with_rendering(Ok(shown), &[], &[], PipelineRendering::Text),
        ExitCode::SUCCESS
    );
}

#[test]
fn strip_ansi_removes_csi_and_osc_sequences() {
    use super::normalize::strip_ansi;

    assert_eq!(strip_ansi("plain"), "plain");
    assert_eq!(
        strip_ansi("\u{1b}[1m\u{1b}[4mUsage:\u{1b}[0m x"),
        "Usage: x"
    );
    assert_eq!(
        strip_ansi("\u{1b}]8;;http://x\u{07}link\u{1b}]8;;\u{07}"),
        "link"
    );
    assert_eq!(strip_ansi("tail\u{1b}["), "tail");
    assert_eq!(strip_ansi("héllo \u{1b}[31mred\u{1b}[0m"), "héllo red");
}

#[test]
fn styled_allowed_follows_terminal_rules() {
    use super::pipeline::styled_allowed;

    assert!(styled_allowed(true, false, false, false, false));
    assert!(!styled_allowed(false, false, false, false, false));
    assert!(!styled_allowed(false, true, true, true, true));
    assert!(!styled_allowed(true, false, true, false, false));
    assert!(!styled_allowed(true, false, false, true, false));
    assert!(!styled_allowed(true, false, false, false, true));
}

#[test]
fn normalize_strips_display_styles_unless_the_stream_is_styled() {
    use super::normalize::normalize_sync_outcome;

    let styled = StyledStreams {
        stdout: true,
        stderr: true,
    };
    let shown = normalize_sync_outcome(
        Ok(SyncOutcome::Display("\u{1b}[1mhi\u{1b}[0m".to_string())),
        PipelineRendering::Text,
        styled,
    );
    let CommandOutcome::Success(text) = shown else {
        panic!("expected success outcome");
    };
    assert_eq!(text, "\u{1b}[1mhi\u{1b}[0m");

    let plain = normalize_sync_outcome(
        Ok(SyncOutcome::Display("\u{1b}[1mhi\u{1b}[0m".to_string())),
        PipelineRendering::Text,
        StyledStreams::default(),
    );
    let CommandOutcome::Success(text) = plain else {
        panic!("expected success outcome");
    };
    assert_eq!(text, "hi");

    let returned = normalize_sync_outcome(
        Ok(SyncOutcome::Returned(
            Box::new("\u{1b}[31mkeep\u{1b}[0m".to_string()) as Box<dyn Any>,
        )),
        PipelineRendering::Text,
        StyledStreams::default(),
    );
    let CommandOutcome::Success(text) = returned else {
        panic!("expected success outcome");
    };
    assert!(text.contains("\u{1b}[31mkeep"), "handler payload: {text:?}");
}

#[cfg(feature = "color")]
#[test]
fn normalize_strips_error_styles_unless_stderr_is_styled() {
    use super::normalize::normalize_sync_outcome;

    let styled_error = || CommandError::general("\u{1b}[31mboom\u{1b}[0m");
    let plain = normalize_sync_outcome(
        Err(styled_error()),
        PipelineRendering::Text,
        StyledStreams::default(),
    );
    let CommandOutcome::Failure(failure) = plain else {
        panic!("expected failure");
    };
    assert_eq!(failure.message(), "boom");

    let styled = normalize_sync_outcome(
        Err(styled_error()),
        PipelineRendering::Text,
        StyledStreams {
            stdout: true,
            stderr: true,
        },
    );
    let CommandOutcome::Failure(failure) = styled else {
        panic!("expected failure");
    };
    assert_eq!(failure.message(), "\u{1b}[31mboom\u{1b}[0m");
}

#[cfg(feature = "color")]
#[test]
fn machine_secondary_failures_are_sanitized() {
    use super::mode::StyledStreams;
    use super::render::render_with_secondary_and_styling;

    // Borrowed machine rendering strips ANSI from secondary messages
    // without rebuilding owned failures.
    let failure = SecondaryFailure::new(
        LifecyclePhase::Finally,
        CommandError::general("\u{1b}[31mcleanup\u{1b}[0m"),
    );
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let code = render_with_secondary_and_styling(
        CommandOutcome::Success(String::new()),
        &[failure],
        &[],
        PipelineRendering::Machine,
        StyledStreams::default(),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::FAILURE);
    let stderr = String::from_utf8(stderr).unwrap();
    assert!(stderr.contains("\"message\":\"cleanup\""), "{stderr}");
    assert!(!stderr.contains('\u{1b}'), "{stderr}");
}

fn secondary(phase: LifecyclePhase, error: CommandError) -> SecondaryFailure {
    SecondaryFailure::new(phase, error)
}

/// Renders one outcome with secondaries into fresh stdout/stderr strings.
fn render(
    outcome: CommandOutcome<String>,
    secondaries: &[SecondaryFailure],
) -> (ExitCode, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = render_text_with_secondary(outcome, secondaries, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn primary_failure_keeps_its_code_and_secondaries_follow_on_stderr() {
    let secondaries = [
        secondary(
            LifecyclePhase::After,
            CommandError::general("after hook boom"),
        ),
        secondary(
            LifecyclePhase::Finally,
            CommandError::custom(7, "finally boom").unwrap(),
        ),
    ];
    let (code, stdout, stderr) = render(
        CommandOutcome::Failure(CommandError::invalid_usage("handler failed")),
        &secondaries,
    );
    assert_eq!(code, ExitCode::from(2));
    assert!(stdout.is_empty());
    assert_eq!(
        stderr,
        "handler failed\n\
         after hook failure: after hook boom\n\
         finally hook failure: finally boom\n"
    );
}

#[test]
fn success_with_secondary_promotes_first_secondary_code() {
    let secondaries = [
        secondary(
            LifecyclePhase::After,
            CommandError::invalid_usage("after boom"),
        ),
        secondary(
            LifecyclePhase::Finally,
            CommandError::general("finally boom"),
        ),
    ];
    let (code, stdout, stderr) =
        render(CommandOutcome::Success("done\n".to_string()), &secondaries);
    assert_eq!(code, ExitCode::from(2));
    assert_eq!(stdout, "done\n");
    assert_eq!(
        stderr,
        "after hook failure: after boom\nfinally hook failure: finally boom\n"
    );
}

#[test]
fn explicit_exit_with_secondary_uses_first_secondary_code() {
    // With no primary *failure*, the first secondary fixes the process
    // status, including over an explicit exit status.
    let secondaries = [secondary(
        LifecyclePhase::Finally,
        CommandError::general("finally boom"),
    )];
    let (code, _stdout, stderr) = render(
        CommandOutcome::ExplicitExit(ExitCode::from(7)),
        &secondaries,
    );
    assert_eq!(code, ExitCode::FAILURE);
    assert_eq!(stderr, "finally hook failure: finally boom\n");
}

#[test]
fn primary_custom_failure_keeps_its_code_and_secondaries_follow() {
    // A validated custom code is the status, reported after every
    // secondary; out-of-range codes are unrepresentable through
    // `CommandError::custom` (see `output_failures`).
    let secondaries = [secondary(
        LifecyclePhase::Finally,
        CommandError::general("finally boom"),
    )];
    let (code, stdout, stderr) = render(
        CommandOutcome::Failure(CommandError::custom(7, "before failed").unwrap()),
        &secondaries,
    );
    assert_eq!(code, ExitCode::from(7));
    assert!(stdout.is_empty());
    assert_eq!(
        stderr,
        "before failed\nfinally hook failure: finally boom\n"
    );
}

#[test]
fn secondary_message_ending_in_newline_is_not_doubled() {
    let secondaries = [secondary(
        LifecyclePhase::Finally,
        CommandError::general("cleanup failed\n"),
    )];
    let (code, _stdout, stderr) = render(CommandOutcome::Success(String::new()), &secondaries);
    assert_eq!(code, ExitCode::FAILURE);
    assert_eq!(stderr, "finally hook failure: cleanup failed\n");
}

#[test]
fn pipeline_normalizes_display_returned_and_err_through_one_path() {
    // Display text is already formatted and passes verbatim.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_pipeline_with_rendering(
        Ok(SyncOutcome::Display("help\n".to_string())),
        &[],
        &[],
        PipelineRendering::Text,
        &mut out,
        &mut err,
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(String::from_utf8(out).unwrap(), "help\n");
    assert!(err.is_empty());

    // A returned native String is normalized (terminated once) by the
    // same pipeline before any write.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let returned = SyncOutcome::Returned(Box::new("value".to_string()) as Box<dyn Any>);
    let code = run_pipeline_with_rendering(
        Ok(returned),
        &[],
        &[],
        PipelineRendering::Text,
        &mut out,
        &mut err,
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(String::from_utf8(out).unwrap(), "value\n");
    assert!(err.is_empty());

    // An unsupported returned type fails the invocation inside the
    // pipeline: nothing reaches stdout, the diagnostic uses stderr.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let returned = SyncOutcome::Returned(Box::new(17_u16) as Box<dyn Any>);
    let code = run_pipeline_with_rendering(
        Ok(returned),
        &[],
        &[],
        PipelineRendering::Text,
        &mut out,
        &mut err,
    );
    assert_eq!(code, ExitCode::FAILURE);
    assert!(out.is_empty());
    assert!(
        String::from_utf8(err)
            .unwrap()
            .contains("unsupported handler return")
    );

    // A classified Err keeps its message and portable status.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_pipeline_with_rendering(
        Err(CommandError::invalid_usage("bad argument")),
        &[],
        &[],
        PipelineRendering::Text,
        &mut out,
        &mut err,
    );
    assert_eq!(code, ExitCode::from(2));
    assert!(out.is_empty());
    assert_eq!(String::from_utf8(err).unwrap(), "bad argument\n");
}

#[test]
fn text_messages_route_every_level_to_the_diagnostics_sink_terminated_once() {
    // The routing table, text column: info, warning and
    // error are all diagnostics, so the helper writes each level
    // to the diagnostics sink it is handed, terminated exactly
    // once (added when missing, kept when present).
    for level in [
        MessageLevel::Info,
        MessageLevel::Warning,
        MessageLevel::Error,
    ] {
        let mut stderr: Vec<u8> = Vec::new();
        write_text_message(&mut stderr, level, "note", false).unwrap();
        assert_eq!(String::from_utf8(stderr).unwrap(), "note\n", "{level:?}");

        let mut stderr: Vec<u8> = Vec::new();
        write_text_message(&mut stderr, level, "note\n", false).unwrap();
        assert_eq!(String::from_utf8(stderr).unwrap(), "note\n", "{level:?}");
    }
}

#[test]
fn styled_messages_wrap_the_level_color_and_reset_before_the_terminator() {
    for (level, prefix) in [
        (MessageLevel::Info, "\x1b[36m"),
        (MessageLevel::Warning, "\x1b[33m"),
        (MessageLevel::Error, "\x1b[31m"),
    ] {
        let mut stderr: Vec<u8> = Vec::new();
        write_text_message(&mut stderr, level, "note", true).unwrap();
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            format!("{prefix}note\x1b[0m\n"),
            "{level:?} unterminated"
        );

        // An already-terminated message keeps exactly one `\n`,
        // after the reset, never doubled.
        let mut stderr: Vec<u8> = Vec::new();
        write_text_message(&mut stderr, level, "note\n", true).unwrap();
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            format!("{prefix}note\x1b[0m\n"),
            "{level:?} terminated"
        );
    }
}

#[test]
fn styled_empty_messages_emit_no_escape_codes() {
    // A blank line carries no styling: codes around nothing
    // would only risk leaking color state into the next line.
    // A core of only line breaks (any count, CR or LF) is
    // nothing to style and passes through plain, terminated
    // exactly as the unstyled path terminates it.
    for (text, expected) in [("", "\n"), ("\n", "\n"), ("\n\n", "\n\n"), ("\r\n", "\r\n")] {
        let mut stderr: Vec<u8> = Vec::new();
        write_text_message(&mut stderr, MessageLevel::Error, text, true).unwrap();
        assert_eq!(String::from_utf8(stderr).unwrap(), expected, "{text:?}");
    }
}

#[test]
fn no_secondary_keeps_the_existing_rendering() {
    let (code, _stdout, stderr) = render(CommandOutcome::ExplicitExit(ExitCode::from(7)), &[]);
    // An explicit native ExitCode(7) reduces to FAILURE at the status
    // mapping; it is not a classified custom failure.
    assert_eq!(code, ExitCode::FAILURE);
    assert!(stderr.is_empty());

    let (code, stdout, stderr) = render(CommandOutcome::Success("done\n".to_string()), &[]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(stdout, "done\n");
    assert!(stderr.is_empty());
}

#[test]
fn machine_pipeline_truth_table_through_the_one_path() {
    // Display text (help/version) stays verbatim under machine mode.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_pipeline_with_rendering(
        Ok(SyncOutcome::Display("help\n".to_string())),
        &[],
        &[],
        PipelineRendering::Machine,
        &mut out,
        &mut err,
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(String::from_utf8(out).unwrap(), "help\n");
    assert!(err.is_empty());

    // Native String verbatim; () and ExitCode emit no payload.
    for (value, expected_out, expected_code) in [
        (
            Box::new("value".to_string()) as Box<dyn Any>,
            "value\n",
            ExitCode::SUCCESS,
        ),
        (Box::new(()) as Box<dyn Any>, "", ExitCode::SUCCESS),
        (
            Box::new(ExitCode::from(7)) as Box<dyn Any>,
            "",
            ExitCode::FAILURE,
        ),
    ] {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_pipeline_with_rendering(
            Ok(SyncOutcome::Returned(value)),
            &[],
            &[],
            PipelineRendering::Machine,
            &mut out,
            &mut err,
        );
        assert_eq!(code, expected_code);
        assert_eq!(String::from_utf8(out).unwrap(), expected_out);
        assert!(err.is_empty());
    }

    // A JSON-capable custom payload renders its JSON; a text-only
    // custom payload that reaches rendering (guard bypassed) fails
    // instead of leaking text.
    let custom = PreservedNative::Custom {
        text: Some("count: 3".to_string()),
        json: Some("{\"count\":3}".to_string()),
    };
    match custom.into_machine_outcome() {
        CommandOutcome::Success(text) => assert_eq!(text, "{\"count\":3}\n"),
        other => panic!("expected JSON success, got {other:?}"),
    }
    let slipped = PreservedNative::Custom {
        text: Some("count: 3".to_string()),
        json: None,
    };
    match slipped.into_machine_outcome() {
        CommandOutcome::Failure(error) => {
            assert!(error.message().contains("no JSON capability"));
            assert_eq!(error.exit_code(), 1);
        }
        other => panic!("expected capability failure, got {other:?}"),
    }
}

#[test]
fn invoke_with_mode_rejects_text_only_before_the_handler_sync_and_async() {
    use std::cell::Cell;

    use crate::commands::command_output::CommandOutput;

    struct TextOnly;
    impl CommandOutput for TextOnly {
        fn render_text(&self) -> Option<String> {
            Some("words".to_string())
        }
    }
    impl NativeValue for TextOnly {
        fn preserved_value(self) -> PreservedNative {
            PreservedNative::Text("words".to_string())
        }
    }

    let ran = Cell::new(false);
    let error = invoke_native_with_mode(OutputMode::Machine, || {
        ran.set(true);
        Ok::<TextOnly, CommandError>(TextOnly)
    })
    .expect_err("text-only return must be rejected in machine mode");
    assert!(!ran.get(), "handler closure must not evaluate");
    assert!(error.message().contains("no JSON capability"));

    // Text mode and capable native returns still run.
    let ran = Cell::new(false);
    invoke_native_with_mode(OutputMode::Text, || {
        ran.set(true);
        Ok::<TextOnly, CommandError>(TextOnly)
    })
    .expect("text mode runs a text-only return");
    assert!(ran.get());
    // Single authority: capability declared only on CommandOutput
    // (no mirror on the internal seam) passes the machine guard.
    struct Capable;
    impl CommandOutput for Capable {
        const JSON_CAPABLE: bool = true;

        fn render_text(&self) -> Option<String> {
            Some("words".to_string())
        }

        fn render_json(&self) -> Option<String> {
            Some("{}".to_string())
        }
    }
    impl NativeValue for Capable {
        fn preserved_value(self) -> PreservedNative {
            normalize_command_output_preserved(self)
        }
    }
    let ran = Cell::new(false);
    invoke_native_with_mode(OutputMode::Machine, || {
        ran.set(true);
        Ok::<Capable, CommandError>(Capable)
    })
    .expect("CommandOutput-declared capability passes the machine guard");
    assert!(ran.get());

    let boxed = invoke_native_with_mode(OutputMode::Machine, || {
        Ok::<String, CommandError>("value".to_string())
    })
    .expect("native String is machine-capable");
    assert_eq!(
        *boxed.downcast::<String>().expect("String boxes raw"),
        "value"
    );

    let ran = Cell::new(false);
    let error = coconsole_test_support::complete(invoke_native_async_with_mode(
        OutputMode::Machine,
        || {
            ran.set(true);
            async move { Ok::<TextOnly, CommandError>(TextOnly) }
        },
    ))
    .expect_err("async text-only return must be rejected in machine mode");
    assert!(!ran.get(), "async handler closure must not evaluate");
    assert!(error.message().contains("no JSON capability"));
}

#[test]
fn text_mode_preservation_skips_json_rendering() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::commands::command_output::CommandOutput;

    static JSON_RENDERS: AtomicUsize = AtomicUsize::new(0);

    struct Counted;
    impl CommandOutput for Counted {
        const JSON_CAPABLE: bool = true;

        fn render_text(&self) -> Option<String> {
            Some("words".to_string())
        }

        fn render_json(&self) -> Option<String> {
            JSON_RENDERS.fetch_add(1, Ordering::SeqCst);
            Some("{}".to_string())
        }
    }
    impl NativeValue for Counted {
        fn preserved_value(self) -> PreservedNative {
            normalize_command_output_preserved(self)
        }

        fn preserved_value_for(self, want_json: bool) -> PreservedNative {
            normalize_command_output_preserved_for(self, want_json)
        }
    }

    let boxed = invoke_native_with_mode(OutputMode::Text, || Ok::<Counted, CommandError>(Counted))
        .expect("text mode runs a JSON-capable return");
    let outcome = preserve_erased_native_return(boxed).into_outcome();
    assert_eq!(
        JSON_RENDERS.load(Ordering::SeqCst),
        0,
        "text mode must not render the JSON payload"
    );
    assert!(matches!(outcome, CommandOutcome::Success(text) if text == "words\n"));

    let boxed =
        invoke_native_with_mode(OutputMode::Machine, || Ok::<Counted, CommandError>(Counted))
            .expect("machine mode runs a JSON-capable return");
    let outcome = preserve_erased_native_return(boxed).into_machine_outcome();
    assert_eq!(
        JSON_RENDERS.load(Ordering::SeqCst),
        1,
        "machine mode renders the JSON payload once"
    );
    assert!(matches!(outcome, CommandOutcome::Success(text) if text == "{}\n"));
}

#[test]
fn machine_failure_writes_one_versioned_document_and_keeps_primary_code() {
    // In machine rendering a primary failure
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
    // custom codes are validated at construction, so the
    // code in the one document is the process status — no
    // post-document collapse and no second stderr line (the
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
    // Machine-success cell: no error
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

#[test]
fn text_stdout_failure_reports_output_diagnostic_then_secondaries() {
    // The output-failure line leads (it is the primary delivery
    // failure), secondaries still follow on the working stderr,
    // and the stdout class fixes the status.
    let mut stdout = ScriptedWriter::new(vec![ScriptStep::Err(io::ErrorKind::BrokenPipe)], vec![]);
    let mut stderr: Vec<u8> = Vec::new();
    let secondaries = [secondary(
        LifecyclePhase::Finally,
        CommandError::general("finally boom"),
    )];
    let code = render_text_with_secondary(
        CommandOutcome::Success("done\n".to_string()),
        &secondaries,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::from(141));
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "could not write command result to stdout: broken pipe\n\
         finally hook failure: finally boom\n"
    );
}

#[test]
fn text_stderr_failure_skips_secondary_lines_without_retry() {
    // Once stderr fails on the primary line, no secondary line
    // is attempted and the primary code stands.
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr = ScriptedWriter::new(vec![ScriptStep::Err(io::ErrorKind::BrokenPipe)], vec![]);
    let secondaries = [secondary(
        LifecyclePhase::Finally,
        CommandError::general("finally boom"),
    )];
    let code = render_text_with_secondary(
        CommandOutcome::Failure(CommandError::invalid_usage("handler failed")),
        &secondaries,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::from(2));
    assert_eq!(stderr.write_calls(), 1);
}

#[test]
fn machine_stdout_broken_pipe_folds_output_diagnostic_and_maps_141() {
    // The success payload never arrived, so the invocation failed
    // to deliver — the document carries `error: null` plus the
    // folded output diagnostic (handler diagnostics fold too, as
    // on any failure), and the process status is the matrix
    // mapping, not a document code.
    let mut stdout = ScriptedWriter::new(vec![ScriptStep::Err(io::ErrorKind::BrokenPipe)], vec![]);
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
    assert!(stdout.received().is_empty());
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "{\"version\":\"1.0.0\",\"error\":null,\
         \"secondary_failures\":[],\
         \"diagnostics\":[{\"level\":\"warning\",\"message\":\"heads up\"},{\"level\":\"error\",\"message\":\"could not write command result to stdout: broken pipe\"}]}\n"
    );
}

#[test]
fn machine_stdout_partial_write_folds_partial_diagnostic_and_maps_failure() {
    let mut stdout = ScriptedWriter::new(
        vec![
            ScriptStep::Accept(3),
            ScriptStep::Err(io::ErrorKind::BrokenPipe),
        ],
        vec![],
    );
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
    assert_eq!(stdout.received(), b"pay");
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "{\"version\":\"1.0.0\",\"error\":null,\
         \"secondary_failures\":[],\
         \"diagnostics\":[{\"level\":\"error\",\"message\":\"could not write command result to stdout: partial write after 3 bytes: broken pipe\"}]}\n"
    );
}

#[test]
fn machine_stdout_failure_with_secondaries_folds_everything_and_maps_141() {
    // Success payload plus a finally failure: the stdout class
    // supersedes the secondary status (payload undelivered) while
    // the secondary still folds into the one document.
    let mut stdout = ScriptedWriter::new(vec![ScriptStep::Err(io::ErrorKind::BrokenPipe)], vec![]);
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
         \"secondary_failures\":[{\"phase\":\"finally\",\"kind\":\"custom\",\"message\":\"cleanup failed\",\"exit_code\":7}],\
         \"diagnostics\":[{\"level\":\"error\",\"message\":\"could not write command result to stdout: broken pipe\"}]}\n"
    );
}

#[test]
fn machine_stderr_failure_keeps_primary_code_without_retry() {
    // The document write itself fails; the primary code stands
    // and nothing is written twice.
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr = ScriptedWriter::new(vec![ScriptStep::Err(io::ErrorKind::BrokenPipe)], vec![]);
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
    assert_eq!(stderr.write_calls(), 1, "one document attempt, no retry");
}

#[test]
fn machine_stderr_flush_failure_keeps_primary_code() {
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr = ScriptedWriter::new(
        vec![],
        vec![ScriptStep::Err(io::ErrorKind::PermissionDenied)],
    );
    let code = render_with_secondary_and_rendering(
        CommandOutcome::Failure(CommandError::general("handler failed")),
        &[],
        &[],
        PipelineRendering::Machine,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::FAILURE);
    assert_eq!(stderr.flush_calls(), 1);
    assert_eq!(
        String::from_utf8(stderr.received().to_vec()).unwrap(),
        "{\"version\":\"1.0.0\",\"error\":{\"kind\":\"general_failure\",\"message\":\"handler failed\",\"exit_code\":1},\"secondary_failures\":[],\"diagnostics\":[]}\n"
    );
}

#[test]
fn empty_primary_message_renders_one_blank_line() {
    // Message termination policy: an empty diagnostic is exactly
    // one blank line on stderr, with the primary code as status.
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let code = render_text_with_secondary(
        CommandOutcome::Failure(CommandError::general("")),
        &[],
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::FAILURE);
    assert!(stdout.is_empty());
    assert_eq!(String::from_utf8(stderr).unwrap(), "\n");
}
