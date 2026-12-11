//! Native text payload, diagnostic streams, and process status are independent.

use std::{io, process::ExitCode};

use coconsole::__internal::{CommandError, CommandOutcome, normalize_native_return, render_text};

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
fn unrepresentable_custom_status_is_rejected_at_construction() {
    // 06.14: the former late render-time rejection is now a
    // construction-time typed rejection carrying the code.
    let invalid = CommandError::custom(256, "rejected").unwrap_err();
    assert_eq!(invalid.code(), 256);
    assert_eq!(invalid.to_string(), "invalid custom exit code: 256");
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
