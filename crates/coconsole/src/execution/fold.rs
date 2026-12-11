//! Parse-result folding: parse outcomes become [`ExecOutcome`] tuples
//! without starting dispatch, plus the plain-result surfacing helper.

use std::ffi::OsString;
use std::future::Future;
use std::pin::Pin;

use crate::console::surface_dropped_diagnostics;
use crate::core_contracts::error::CommandError;
use crate::core_contracts::outcome::SecondaryFailure;
use crate::machine_error::MachineDiagnostic;
use crate::parser::{Invocation, ParseOutcome, Parser};
use crate::text_output::OutputMode;

use super::abi::SyncOutcome;

pub(super) fn parse<I, T>(
    parser: Parser,
    version: Option<&str>,
    args: I,
) -> Result<ParseOutcome, CommandError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    match version {
        Some(version) => parser.with_version(version).parse(args),
        None => parser.parse(args),
    }
}

pub(super) fn missing_descriptor() -> ExecOutcome {
    error_outcome(CommandError::general("missing selected command descriptor"))
}

/// Outcome for a parse failure: no secondaries, text mode, no diagnostics.
pub(super) fn error_outcome(error: CommandError) -> ExecOutcome {
    (Err(error), Vec::new(), OutputMode::Text, Vec::new())
}

/// Outcome for display text (help/version): no secondaries or diagnostics.
pub(super) fn display_outcome(text: String) -> ExecOutcome {
    (
        Ok(SyncOutcome::Display(text)),
        Vec::new(),
        OutputMode::Text,
        Vec::new(),
    )
}

/// Surfaces dropped diagnostics on stderr and returns the primary outcome
/// of a plain (non-captured) executor call.
pub(super) fn plain_result(outcome: ExecOutcome) -> Result<SyncOutcome, CommandError> {
    let (primary, _secondary, _mode, diagnostics) = outcome;
    surface_dropped_diagnostics(&mut std::io::stderr().lock(), &diagnostics);
    primary
}

/// Folds a parse result into the `(primary, secondary, mode,
/// diagnostics)` tuple every `_full` executor returns: parse
/// failures and help/version carry no secondary failures or
/// captured diagnostics and resolve text (display text renders
/// verbatim under every mode); only dispatch into a selected leaf
/// can produce secondaries, handler diagnostics captured in
/// machine mode, or a resolved machine mode.
pub(crate) fn execute_full(
    result: Result<ParseOutcome, CommandError>,
    selected: impl FnOnce(
        &Invocation,
    ) -> (
        Result<SyncOutcome, CommandError>,
        Vec<SecondaryFailure>,
        OutputMode,
        Vec<MachineDiagnostic>,
    ),
) -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
    Vec<MachineDiagnostic>,
) {
    // Secondary failures.
    match result {
        Err(error) => error_outcome(error),
        Ok(ParseOutcome::Help(text) | ParseOutcome::Version(text)) => display_outcome(text),
        Ok(ParseOutcome::Invoke(input)) => selected(&input),
    }
}

/// One executed invocation: primary outcome, secondary failures,
/// resolved output mode, and captured machine diagnostics.
pub(crate) type ExecOutcome = (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
    Vec<MachineDiagnostic>,
);

/// Asynchronous counterpart of [`execute_full`]: fold a parse result
/// into the [`ExecOutcome`] tuple, awaiting the selected leaf.
pub(crate) async fn execute_full_async<'a>(
    result: Result<ParseOutcome, CommandError>,
    selected: impl FnOnce(Invocation) -> Pin<Box<dyn Future<Output = ExecOutcome> + 'a>>,
) -> ExecOutcome {
    match result {
        Err(error) => error_outcome(error),
        Ok(ParseOutcome::Help(text) | ParseOutcome::Version(text)) => display_outcome(text),
        Ok(ParseOutcome::Invoke(input)) => selected(input).await,
    }
}

/// Split a parse result into the outcome to return directly (parse
/// failure or display text, neither of which may start a runtime or
/// dispatch) or the invocation to execute.
#[cfg(feature = "tokio")]
pub(super) fn unwrap_invoke(
    result: Result<ParseOutcome, CommandError>,
) -> Result<Invocation, ExecOutcome> {
    match result {
        Err(error) => Err(error_outcome(error)),
        Ok(ParseOutcome::Help(text) | ParseOutcome::Version(text)) => Err(display_outcome(text)),
        Ok(ParseOutcome::Invoke(input)) => Ok(input),
    }
}
