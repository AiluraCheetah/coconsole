use super::*;
use crate::execution::SyncOutcome;
use std::any::Any;

#[test]
fn write_process_result_full_reduces_nonzero_native_exit_code_to_failure() {
    // D25 (06.14): a native ExitCode return reduces to binary
    // success/failure in the status mapping; SUCCESS stays SUCCESS.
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

fn secondary(phase: LifecyclePhase, error: CommandError) -> SecondaryFailure {
    SecondaryFailure::new(phase, error)
}

#[test]
fn primary_failure_keeps_its_code_and_secondaries_follow_on_stderr() {
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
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
    let code = render_text_with_secondary(
        CommandOutcome::Failure(CommandError::invalid_usage("handler failed")),
        &secondaries,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::from(2));
    assert!(stdout.is_empty());
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "handler failed\n\
         after hook failure: after hook boom\n\
         finally hook failure: finally boom\n"
    );
}

#[test]
fn success_with_secondary_promotes_first_secondary_code() {
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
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
    let code = render_text_with_secondary(
        CommandOutcome::Success("done\n".to_string()),
        &secondaries,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::from(2));
    assert_eq!(String::from_utf8(stdout).unwrap(), "done\n");
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "after hook failure: after boom\nfinally hook failure: finally boom\n"
    );
}

#[test]
fn explicit_exit_with_secondary_uses_first_secondary_code() {
    // Decided in #209 (S6): with no primary *failure*, the first
    // secondary fixes the process status, including over an explicit
    // exit status.
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let secondaries = [secondary(
        LifecyclePhase::Finally,
        CommandError::general("finally boom"),
    )];
    let code = render_text_with_secondary(
        CommandOutcome::ExplicitExit(ExitCode::from(7)),
        &secondaries,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::FAILURE);
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "finally hook failure: finally boom\n"
    );
}

#[test]
fn primary_custom_failure_keeps_its_code_and_secondaries_follow() {
    // 06.14: a validated custom code is the status, reported after
    // every secondary; out-of-range codes are unrepresentable
    // through `CommandError::custom` (see `output_failures`).
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let secondaries = [secondary(
        LifecyclePhase::Finally,
        CommandError::general("finally boom"),
    )];
    let code = render_text_with_secondary(
        CommandOutcome::Failure(CommandError::custom(7, "before failed").unwrap()),
        &secondaries,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::from(7));
    assert!(stdout.is_empty());
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "before failed\nfinally hook failure: finally boom\n"
    );
}

#[test]
fn secondary_message_ending_in_newline_is_not_doubled() {
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let secondaries = [secondary(
        LifecyclePhase::Finally,
        CommandError::general("cleanup failed\n"),
    )];
    let code = render_text_with_secondary(
        CommandOutcome::Success(String::new()),
        &secondaries,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::FAILURE);
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "finally hook failure: cleanup failed\n"
    );
}

#[test]
fn pipeline_normalizes_display_returned_and_err_through_one_path() {
    // Display text is already formatted and passes verbatim.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_text_pipeline_with_rendering(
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
    let code = run_text_pipeline_with_rendering(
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
    let code = run_text_pipeline_with_rendering(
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
    let code = run_text_pipeline_with_rendering(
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
    // The 06.05 routing table, text column: info, warning and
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
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let code = render_text_with_secondary(
        CommandOutcome::ExplicitExit(ExitCode::from(7)),
        &[],
        &mut stdout,
        &mut stderr,
    );
    // D25: an explicit native ExitCode(7) reduces to FAILURE at
    // the status mapping; it is not a classified custom failure.
    assert_eq!(code, ExitCode::FAILURE);
    assert!(stderr.is_empty());

    let code = render_text_with_secondary(
        CommandOutcome::Success("done\n".to_string()),
        &[],
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(String::from_utf8(stdout).unwrap(), "done\n");
    assert!(stderr.is_empty());
}

#[test]
fn machine_pipeline_truth_table_through_the_one_path() {
    // Display text (help/version) stays verbatim under machine mode.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_text_pipeline_with_rendering(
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
        let code = run_text_pipeline_with_rendering(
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

    use crate::command_output::CommandOutput;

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

/// A stdout sink whose every write fails immediately (06.17).
struct BrokenStdout {
    kind: io::ErrorKind,
}

impl io::Write for BrokenStdout {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(self.kind, "sink closed"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A stderr sink counting write attempts (06.17 no-retry pin).
struct CountingBrokenStderr {
    write_calls: usize,
}

impl io::Write for CountingBrokenStderr {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        self.write_calls += 1;
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "sink closed"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn text_stdout_failure_reports_output_diagnostic_then_secondaries() {
    // 06.17 text rendering: the output-failure line leads (it is
    // the primary delivery failure), secondaries still follow on
    // the working stderr, and the stdout class fixes the status.
    let mut stdout = BrokenStdout {
        kind: io::ErrorKind::BrokenPipe,
    };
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
        "could not write command result to stdout: sink closed\n\
         finally hook failure: finally boom\n"
    );
}

#[test]
fn text_stderr_failure_skips_secondary_lines_without_retry() {
    // D37: once stderr fails on the primary line, no secondary
    // line is attempted and the primary code stands.
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr = CountingBrokenStderr { write_calls: 0 };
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
    assert_eq!(stderr.write_calls, 1);
}
