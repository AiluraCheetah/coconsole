//! Native text outcomes and the portable process exit boundary.

use std::{
    any::Any,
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
    native_return::<()>(value)
        .or_else(native_return::<String>)
        .or_else(native_return::<ExitCode>)
        .or_else(native_return::<CommandResult<()>>)
        .or_else(native_return::<CommandResult<String>>)
        .or_else(native_return::<CommandResult<ExitCode>>)
        .unwrap_or_else(|_| {
            CommandOutcome::Failure(CommandError::general(
                "unsupported handler return; use (), String, ExitCode or CommandResult of one of those types",
            ))
        })
}

fn native_return<T: NativeText + 'static>(
    value: Box<dyn Any>,
) -> Result<CommandOutcome<String>, Box<dyn Any>> {
    value.downcast::<T>().map(|value| value.outcome())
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
    fn outcome(self) -> CommandOutcome<String> {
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
/// added to successful text.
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
