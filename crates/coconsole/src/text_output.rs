//! Native text outcomes and the portable process exit boundary.

use std::{
    any::{Any, TypeId},
    future::Future,
    io::{self, Write},
    process::ExitCode,
};

use coconsole_core::{
    error::CommandError,
    lifecycle::{LifecyclePhase, SecondaryFailure},
    outcome::{CommandOutcome, CommandResult},
};

use crate::execution::SyncOutcome;

/// Normalizes native return types by their Rust identity without comparing
/// source spellings. A type alias behaves exactly like its underlying type.
#[doc(hidden)]
pub fn normalize_native_return(value: Box<dyn Any>) -> CommandOutcome<String> {
    match native_return_renderer(value.as_ref().type_id()) {
        Some(render) => render(value),
        None => CommandOutcome::Failure(unsupported_return()),
    }
}

/// Rejects unsupported types before evaluating the generated handler closure.
#[doc(hidden)]
pub fn invoke_native<T: 'static>(
    handler: impl FnOnce() -> Result<T, CommandError>,
) -> Result<Box<dyn Any>, CommandError> {
    if native_return_renderer(TypeId::of::<T>()).is_none() {
        return Err(unsupported_return());
    }
    handler().map(|value| Box::new(value) as Box<dyn Any>)
}

/// Asynchronous counterpart of [`invoke_native`]; it rejects unsupported
/// types before evaluating the generated handler future, so an unsupported async
/// return type never constructs dependencies or polled handler work.
#[doc(hidden)]
pub async fn invoke_native_async<T: 'static, F: Future<Output = Result<T, CommandError>>>(
    handler: impl FnOnce() -> F,
) -> Result<Box<dyn Any>, CommandError> {
    if native_return_renderer(TypeId::of::<T>()).is_none() {
        return Err(unsupported_return());
    }
    handler().await.map(|value| Box::new(value) as Box<dyn Any>)
}

type NativeReturnRenderer = fn(Box<dyn Any>) -> CommandOutcome<String>;

fn native_return_renderer(id: TypeId) -> Option<NativeReturnRenderer> {
    [
        renderer_for::<()>(),
        renderer_for::<String>(),
        renderer_for::<ExitCode>(),
        renderer_for::<CommandResult<()>>(),
        renderer_for::<CommandResult<String>>(),
        renderer_for::<CommandResult<ExitCode>>(),
    ]
    .into_iter()
    .find_map(|(candidate, render)| (candidate == id).then_some(render))
}

fn renderer_for<T: NativeText + 'static>() -> (TypeId, NativeReturnRenderer) {
    (TypeId::of::<T>(), |value| match value.downcast::<T>() {
        Ok(value) => value.outcome(),
        Err(_) => CommandOutcome::Failure(unsupported_return()),
    })
}

fn unsupported_return() -> CommandError {
    CommandError::general(
        "unsupported handler return; use (), String, ExitCode or CommandResult of one of those types",
    )
}

trait NativeText {
    fn outcome(self) -> CommandOutcome<String>;
}

impl NativeText for () {
    fn outcome(self) -> CommandOutcome<String> {
        CommandOutcome::Success(String::new())
    }
}

impl NativeText for String {
    fn outcome(mut self) -> CommandOutcome<String> {
        // Terminal text ends with a newline. Terminate exactly once,
        // preserving interior bytes and an existing terminator; an empty
        // String stays silent like ().
        if !self.is_empty() && !self.ends_with('\n') {
            self.push('\n');
        }
        CommandOutcome::Success(self)
    }
}

impl NativeText for ExitCode {
    fn outcome(self) -> CommandOutcome<String> {
        CommandOutcome::ExplicitExit(self)
    }
}

impl<T: NativeText> NativeText for CommandResult<T> {
    fn outcome(self) -> CommandOutcome<String> {
        match self {
            Ok(value) => value.outcome(),
            Err(error) => CommandOutcome::Failure(error),
        }
    }
}

/// Writes a native outcome to the appropriate stream and chooses its process
/// status. Write failures propagate; no formatting or machine envelope is
/// added here. Native `String` returns arrive already newline-terminated
/// (see `NativeText for String`); display text (help/version) is written
/// verbatim.
#[doc(hidden)]
pub fn render_text(
    result: CommandOutcome<String>,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> io::Result<ExitCode> {
    render_text_with_secondary(result, &[], stdout, stderr)
}

/// Returns a portable exit status for a classified error, rejecting
/// out-of-range custom statuses rather than truncating them.
fn portable_exit_code(code: u16) -> io::Result<ExitCode> {
    // Portable exit status (SPEC-17).
    let code = u8::try_from(code).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("unrepresentable portable exit status: {code}"),
        )
    })?;
    Ok(ExitCode::from(code))
}

/// Lowercase label naming the phase a secondary failure came from.
fn phase_label(phase: LifecyclePhase) -> &'static str {
    match phase {
        LifecyclePhase::Before => "before",
        LifecyclePhase::Handler => "handler",
        LifecyclePhase::After => "after",
        LifecyclePhase::Finally => "finally",
    }
}

/// Writes a native primary outcome plus any secondary after/finally
/// failures, and chooses the process status.
///
/// Precedence is deterministic: a primary failure keeps its message and
/// exit code. Every secondary failure then follows on stderr, one
/// `{phase} hook failure: {message}` line each, in the deterministic
/// order dispatch produced them (after failures in reverse registration
/// order, then finally failures in reverse registration order). When
/// the primary outcome is not a failure (success or explicit exit) but
/// secondaries exist, the first secondary fixes the process status. An
/// out-of-range primary code is rejected only after every secondary has
/// been reported, never before.
pub(crate) fn render_text_with_secondary(
    result: CommandOutcome<String>,
    secondary: &[SecondaryFailure],
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> io::Result<ExitCode> {
    // Secondary-failure precedence (#209, SPEC-15/SPEC-17).
    let primary_is_failure = matches!(result, CommandOutcome::Failure(_));
    // Retain the conversion result until after secondary reporting: an
    // out-of-range primary code must still reject, but only after every
    // secondary failure has been reported on stderr.
    let mut code = match result {
        CommandOutcome::Success(text) => {
            stdout.write_all(text.as_bytes())?;
            Ok(ExitCode::SUCCESS)
        }
        CommandOutcome::ExplicitExit(code) => Ok(code),
        CommandOutcome::Failure(error) => {
            stderr.write_all(error.message().as_bytes())?;
            if !error.message().ends_with('\n') {
                stderr.write_all(b"\n")?;
            }
            portable_exit_code(error.exit_code())
        }
    };
    for failure in secondary {
        let message = failure.error().message();
        stderr.write_all(
            format!("{} hook failure: {message}", phase_label(failure.phase())).as_bytes(),
        )?;
        if !message.ends_with('\n') {
            stderr.write_all(b"\n")?;
        }
    }
    if !primary_is_failure && let Some(first) = secondary.first() {
        code = portable_exit_code(first.error().exit_code());
    }
    code
}

/// Applies the process result policy including secondary after/finally
/// failures: the primary outcome is rendered first, secondaries follow
/// on stderr in deterministic order, and the exit status follows the
/// secondary-failure precedence rule (see [`render_text_with_secondary`]).
pub(crate) fn write_process_result_full(
    result: Result<SyncOutcome, CommandError>,
    secondary: &[SecondaryFailure],
) -> ExitCode {
    // Secondary-failure precedence (#209).
    let outcome = match result {
        Ok(SyncOutcome::Display(text)) => CommandOutcome::Success(text),
        Ok(SyncOutcome::Returned(value)) => normalize_native_return(value),
        Err(error) => CommandOutcome::Failure(error),
    };
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    match render_text_with_secondary(outcome, secondary, &mut stdout, &mut stderr).and_then(
        |code| {
            stdout.flush()?;
            stderr.flush()?;
            Ok(code)
        },
    ) {
        Ok(code) => code,
        Err(error) => {
            let _ = writeln!(stderr, "could not write command result: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Renders a process result into captured buffers instead of process
/// streams, for in-process execution.
pub(crate) fn render_captured(
    result: Result<SyncOutcome, CommandError>,
    secondary: &[SecondaryFailure],
    stdout: &mut Vec<u8>,
    stderr: &mut Vec<u8>,
) -> ExitCode {
    let outcome = match result {
        Ok(SyncOutcome::Display(text)) => CommandOutcome::Success(text),
        Ok(SyncOutcome::Returned(value)) => normalize_native_return(value),
        Err(error) => CommandOutcome::Failure(error),
    };
    match render_text_with_secondary(outcome, secondary, stdout, stderr) {
        Ok(code) => code,
        Err(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::SyncOutcome;

    #[test]
    fn write_process_result_full_returns_the_native_exit_code() {
        let returned = SyncOutcome::Returned(Box::new(ExitCode::from(3)) as Box<dyn Any>);
        assert_eq!(
            write_process_result_full(Ok(returned), &[]),
            ExitCode::from(3)
        );

        let shown = SyncOutcome::Display(String::new());
        assert_eq!(write_process_result_full(Ok(shown), &[]), ExitCode::SUCCESS);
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
                CommandError::custom(7, "finally boom"),
            ),
        ];
        let code = render_text_with_secondary(
            CommandOutcome::Failure(CommandError::invalid_usage("handler failed")),
            &secondaries,
            &mut stdout,
            &mut stderr,
        )
        .unwrap();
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
        )
        .unwrap();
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
        )
        .unwrap();
        assert_eq!(code, ExitCode::FAILURE);
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            "finally hook failure: finally boom\n"
        );
    }

    #[test]
    fn out_of_range_primary_still_reports_secondaries_before_error() {
        let mut stdout: Vec<u8> = Vec::new();
        let mut stderr: Vec<u8> = Vec::new();
        let secondaries = [secondary(
            LifecyclePhase::Finally,
            CommandError::general("finally boom"),
        )];
        let error = render_text_with_secondary(
            CommandOutcome::Failure(CommandError::custom(256, "before failed")),
            &secondaries,
            &mut stdout,
            &mut stderr,
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains("256"));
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
        )
        .unwrap();
        assert_eq!(code, ExitCode::FAILURE);
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            "finally hook failure: cleanup failed\n"
        );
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
        )
        .unwrap();
        assert_eq!(code, ExitCode::from(7));
        assert!(stderr.is_empty());

        let code = render_text_with_secondary(
            CommandOutcome::Success("done\n".to_string()),
            &[],
            &mut stdout,
            &mut stderr,
        )
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(String::from_utf8(stdout).unwrap(), "done\n");
        assert!(stderr.is_empty());
    }
}
