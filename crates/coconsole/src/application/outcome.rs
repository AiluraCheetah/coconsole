//! Captured result of one in-process execution.

use std::process::ExitCode;

/// Captured result of one in-process execution.
///
/// Produced by `try_run_with_args` on either composed application
/// type ([`RootApplication::try_run_with_args`] or
/// [`CommandApplication::try_run_with_args`]): the framework's own
/// rendered stdout/stderr (hook `eprintln!` output is process stderr
/// and is NOT captured) plus the process status the same invocation
/// would have returned through `run`/`run_tokio`.
pub struct ProcessOutcome {
    /// The process status for this invocation.
    pub exit_code: ExitCode,
    /// Everything the framework itself wrote to stdout.
    pub stdout: String,
    /// Everything the framework itself wrote to stderr.
    pub stderr: String,
}
