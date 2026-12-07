//! Native text payload, diagnostic streams, and process status are independent.

use std::{io, process::ExitCode};

use coconsole::__internal::{
    CommandError, CommandOutcome, CommandResult, normalize_native_return, render_text,
};

fn render(outcome: CommandOutcome<String>) -> (ExitCode, Vec<u8>, Vec<u8>) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = render_text(outcome, &mut out, &mut err).unwrap();
    (status, out, err)
}

#[test]
fn native_strings_keep_exact_bytes_and_unit_or_status_stay_silent() {
    type AppResult = CommandResult<String>;

    // Native aliases use their Rust identity; no result envelope or extra newline.
    let returned: AppResult = Ok("hello\nworld".into());
    assert_eq!(
        render(normalize_native_return(Box::new(returned))),
        (ExitCode::SUCCESS, b"hello\nworld".to_vec(), Vec::new())
    );
    assert_eq!(
        render(normalize_native_return(Box::new(()))),
        (ExitCode::SUCCESS, Vec::new(), Vec::new())
    );
    assert_eq!(
        render(normalize_native_return(Box::new(ExitCode::from(8)))),
        (ExitCode::from(8), Vec::new(), Vec::new())
    );
    let returned = Ok::<_, CommandError>(ExitCode::from(9));
    assert_eq!(
        render(normalize_native_return(Box::new(returned))),
        (ExitCode::from(9), Vec::new(), Vec::new())
    );
}

#[test]
fn help_or_version_text_is_success_and_never_writes_stderr() {
    // The display fast path already includes its own formatting.
    assert_eq!(
        render(CommandOutcome::Success("tool 1.0\n".into())),
        (ExitCode::SUCCESS, b"tool 1.0\n".to_vec(), Vec::new())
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
        (23, CommandError::custom(23, "rejected"), "rejected\n"),
    ] {
        let returned: CommandResult<()> = Err(failure);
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
fn unrepresentable_custom_status_is_never_truncated() {
    let result = CommandOutcome::Failure(CommandError::custom(256, "rejected"));
    let error = render_text(result, &mut io::sink(), &mut io::sink()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert!(error.to_string().contains("256"));
}

#[test]
fn write_failures_are_not_silently_reported_as_success() {
    let mut closed = &mut [][..];
    let outcome = CommandOutcome::Success("value".into());
    let error = render_text(outcome, &mut closed, &mut io::sink()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::WriteZero);
}
