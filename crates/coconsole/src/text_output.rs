//! Native text outcomes and the portable process exit boundary.

use std::{
    any::{Any, TypeId},
    future::Future,
    io::{self, Write},
    process::ExitCode,
};

use coconsole_core::{
    error::CommandError,
    outcome::{CommandOutcome, CommandResult},
};

use crate::execution::SyncOutcome;

/// Normalize native return types by their Rust identity without comparing
/// source spellings. A type alias behaves exactly like its underlying type.
#[doc(hidden)]
pub fn normalize_native_return(value: Box<dyn Any>) -> CommandOutcome<String> {
    match native_return_renderer(value.as_ref().type_id()) {
        Some(render) => render(value),
        None => CommandOutcome::Failure(unsupported_return()),
    }
}

/// Reject unsupported types before evaluating the generated handler closure.
#[doc(hidden)]
pub fn invoke_native<T: 'static>(
    handler: impl FnOnce() -> Result<T, CommandError>,
) -> Result<Box<dyn Any>, CommandError> {
    if native_return_renderer(TypeId::of::<T>()).is_none() {
        return Err(unsupported_return());
    }
    handler().map(|value| Box::new(value) as Box<dyn Any>)
}

/// Asynchronous counterpart of [`invoke_native`]: reject unsupported types
/// before evaluating the generated handler future, so an unsupported async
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

/// Write a native outcome to the appropriate stream and choose its process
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
    match result {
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
            let code = u8::try_from(error.exit_code()).map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "unrepresentable portable exit status: {}",
                        error.exit_code()
                    ),
                )
            })?;
            Ok(ExitCode::from(code))
        }
    }
}

/// Apply one process result policy to the standalone and hierarchical paths.
pub(crate) fn write_process_result(result: Result<SyncOutcome, CommandError>) -> ExitCode {
    let outcome = match result {
        Ok(SyncOutcome::Display(text)) => CommandOutcome::Success(text),
        Ok(SyncOutcome::Returned(value)) => normalize_native_return(value),
        Err(error) => CommandOutcome::Failure(error),
    };
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    match render_text(outcome, &mut stdout, &mut stderr).and_then(|code| {
        stdout.flush()?;
        stderr.flush()?;
        Ok(code)
    }) {
        Ok(code) => code,
        Err(error) => {
            let _ = writeln!(stderr, "could not write command result: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::SyncOutcome;

    #[test]
    fn write_process_result_returns_the_native_exit_code() {
        let returned = SyncOutcome::Returned(Box::new(ExitCode::from(3)) as Box<dyn Any>);
        assert_eq!(write_process_result(Ok(returned)), ExitCode::from(3));

        let shown = SyncOutcome::Display(String::new());
        assert_eq!(write_process_result(Ok(shown)), ExitCode::SUCCESS);
    }
}
