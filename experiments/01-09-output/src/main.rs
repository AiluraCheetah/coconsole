//! Probe-only result normalization, with text-only builds and selectable stderr modes.
use std::io::{self, Write};
use std::process::ExitCode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Frame {
    Quiet,
    Lines,
    Mixed,
}

struct Problem {
    status: u8,
    message: &'static str,
}

// Implementations are explicit rather than blanket T: Display + Serialize.
trait CommandOutput {
    fn code(&self) -> ExitCode {
        ExitCode::SUCCESS
    }
    fn text(&self) -> Option<String>;
    #[cfg(feature = "json")]
    fn json(&self) -> Option<serde_json::Value>;
}

impl CommandOutput for () {
    fn text(&self) -> Option<String> {
        None
    }
    #[cfg(feature = "json")]
    fn json(&self) -> Option<serde_json::Value> {
        None
    }
}

impl CommandOutput for ExitCode {
    fn code(&self) -> ExitCode {
        *self
    }
    fn text(&self) -> Option<String> {
        None
    }
    #[cfg(feature = "json")]
    fn json(&self) -> Option<serde_json::Value> {
        None
    }
}

impl CommandOutput for String {
    fn text(&self) -> Option<String> {
        Some(self.clone())
    }
    #[cfg(feature = "json")]
    fn json(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!(self))
    }
}

struct Count(u32);

impl CommandOutput for Count {
    fn text(&self) -> Option<String> {
        Some(format!("count: {}", self.0))
    }
    #[cfg(feature = "json")]
    fn json(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({"count": self.0}))
    }
}

fn stdout_payload(value: &impl CommandOutput, machine: bool) -> Option<String> {
    if machine {
        #[cfg(feature = "json")]
        return value.json().map(|v| v.to_string());
        #[cfg(not(feature = "json"))]
        return None;
    }
    value.text()
}

fn primary_line(dst: &mut impl Write, text: &str) -> io::Result<()> {
    // A buffering boundary does not make a write to an arbitrary sink atomic.
    dst.write_all(format!("{text}\n").as_bytes())?;
    dst.flush()
}

fn diagnostic(dst: &mut impl Write, machine: bool, frame: Frame, message: &str) -> io::Result<()> {
    if machine && frame == Frame::Quiet {
        return Ok(());
    }
    #[cfg(feature = "json")]
    if machine && frame == Frame::Lines {
        return primary_line(
            dst,
            &serde_json::json!({"kind":"diagnostic","message":message}).to_string(),
        );
    }
    primary_line(dst, message)
}

fn report(problem: Problem, machine: bool, dst: &mut impl Write) -> ExitCode {
    #[cfg(feature = "json")]
    if machine {
        let _ = primary_line(
            dst,
            &serde_json::json!({"status":problem.status,"kind":"error","message":problem.message})
                .to_string(),
        );
        return ExitCode::from(problem.status);
    }
    let _ = machine; // text-only build has no structured error path
    let _ = primary_line(dst, problem.message);
    ExitCode::from(problem.status)
}

fn execute<T: CommandOutput>(
    result: Result<T, Problem>,
    machine: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> ExitCode {
    match result {
        Err(problem) => report(problem, machine, err),
        Ok(value) => {
            if let Some(payload) = stdout_payload(&value, machine)
                && primary_line(out, &payload).is_err()
            {
                return report(
                    Problem {
                        status: 1,
                        message: "primary output failed",
                    },
                    machine,
                    err,
                );
            }
            value.code()
        }
    }
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut machine = false;
    let mut frame = Frame::Quiet;
    let mut case = None;
    let mut err = io::stderr().lock();
    let mut out = io::stdout().lock();
    for arg in args.by_ref() {
        match arg.as_str() {
            "--json" if !machine && case.is_none() => machine = true,
            "--lines" if frame == Frame::Quiet && case.is_none() => frame = Frame::Lines,
            "--mixed" if frame == Frame::Quiet && case.is_none() => frame = Frame::Mixed,
            _ if case.is_none() && !arg.starts_with('-') => case = Some(arg),
            _ => {
                return report(
                    Problem {
                        status: 2,
                        message: "invalid arguments",
                    },
                    machine,
                    &mut err,
                );
            }
        }
    }
    if machine && !cfg!(feature = "json") {
        return report(
            Problem {
                status: 2,
                message: "JSON not compiled in",
            },
            false,
            &mut err,
        );
    }

    match case.as_deref() {
        Some("unit") => execute(Ok(()), machine, &mut out, &mut err),
        Some("exit") => execute(Ok(ExitCode::from(23)), machine, &mut out, &mut err),
        Some("string") => execute(Ok("hello\nthere".to_owned()), machine, &mut out, &mut err),
        Some("count") => {
            let _ = diagnostic(&mut err, machine, frame, "context\ncontinues");
            execute(Ok(Count(3)), machine, &mut out, &mut err)
        }
        Some("fail") => {
            let _ = diagnostic(&mut err, machine, frame, "context\ncontinues");
            execute::<Count>(
                Err(Problem {
                    status: 1,
                    message: "handler failed",
                }),
                machine,
                &mut out,
                &mut err,
            )
        }
        Some("write-fail") => {
            let _ = diagnostic(&mut err, machine, frame, "context\ncontinues");
            execute(Ok("x".repeat(1_048_576)), machine, &mut out, &mut err)
        }
        _ => report(
            Problem {
                status: 2,
                message: "invalid command",
            },
            machine,
            &mut err,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Broken {
        limit: usize,
        bytes: Vec<u8>,
    }

    impl Write for Broken {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let length = bytes.len().min(self.limit.saturating_sub(self.bytes.len()));
            if length == 0 {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            self.bytes.extend_from_slice(&bytes[..length]);
            Ok(length)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn partial_encoded_bytes_cannot_be_retracted() {
        let mut out = Broken {
            limit: 3,
            bytes: Vec::new(),
        };
        let mut err = Vec::new();
        let status = execute(Ok(Count(3)), false, &mut out, &mut err);
        assert_eq!(status, ExitCode::FAILURE);
        assert_eq!(out.bytes, b"cou");
        assert_eq!(err, b"primary output failed\n");
    }

    #[test]
    fn failed_stderr_does_not_replace_primary_status() {
        let mut no_stderr = Broken {
            limit: 0,
            bytes: Vec::new(),
        };
        let status = report(
            Problem {
                status: 2,
                message: "invalid",
            },
            false,
            &mut no_stderr,
        );
        assert_eq!(status, ExitCode::from(2));
    }
}
