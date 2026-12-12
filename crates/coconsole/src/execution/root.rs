//! Framework-owned Tokio runtime construction and the shared root/tree
//! Tokio execution skeleton. Application-owned executors live with the
//! application model (`application::root`); this module owns only the
//! runtime builder and the orchestration sequence both executors share.

#[cfg(feature = "tokio")]
use super::abi::TokioFlavor;
#[cfg(feature = "tokio")]
use super::abi::resolve_output_mode;
#[cfg(feature = "tokio")]
use super::fold::{ExecOutcome, execute_full_async, unwrap_invoke};
#[cfg(feature = "tokio")]
use crate::core_contracts::error::CommandError;
#[cfg(feature = "tokio")]
use crate::output::OutputMode;
#[cfg(feature = "tokio")]
use crate::parser::{Invocation, ParseOutcome};

/// Runs `future` on a Tokio runtime of the declared flavor, owned by this call.
///
/// The runtime is built here, drives the future to completion, and is
/// dropped before returning; no runtime leaks into the caller. When a Tokio
/// runtime is already current on this thread the call fails instead: the
/// framework never silently creates a nested runtime or `block_on`s from
/// inside one. Callers who already own a runtime poll the asynchronous
/// entry points (`run_async`) on it instead. A `MultiThread` flavor without
/// the `tokio-multithread` feature also fails: the declared choice is never
/// silently downgraded to `current_thread`.
#[cfg(feature = "tokio")]
pub(super) fn block_on_tokio<F>(
    flavor: TokioFlavor,
    future: impl FnOnce() -> F,
) -> Result<F::Output, CommandError>
where
    F: Future,
{
    if tokio::runtime::Handle::try_current().is_ok() {
        return Err(CommandError::general(
            "cannot run on the Tokio integration: already inside a Tokio runtime, and \
             Coconsole does not create nested runtimes or block_on from within one; \
             poll run_async on the runtime you already own instead",
        ));
    }
    let (flavor_name, mut builder) = match flavor {
        TokioFlavor::CurrentThread => (
            "current_thread",
            tokio::runtime::Builder::new_current_thread(),
        ),
        TokioFlavor::MultiThread => {
            #[cfg(feature = "tokio-multithread")]
            {
                ("multi_thread", tokio::runtime::Builder::new_multi_thread())
            }
            #[cfg(not(feature = "tokio-multithread"))]
            {
                return Err(CommandError::general(
                    "cannot create the Tokio multi_thread runtime: the application \
                     declared the multithread opt-in but the tokio-multithread \
                     feature is not enabled; enable it or remove the opt-in",
                ));
            }
        }
    };
    builder.enable_time();
    let runtime = builder.build().map_err(|error| {
        CommandError::general(format!(
            "could not create the Tokio {flavor_name} runtime: {error}"
        ))
        .with_source(error)
    })?;
    Ok(runtime.block_on(future()))
}

/// Shared Tokio skeleton for the root and tree executors: fold the parse
/// result, resolve the output mode for the selected leaf (its
/// `machine_disabled` flag comes from the caller, whose descriptor
/// lookup differs), drive the selected async dispatch on a
/// framework-owned runtime, and fold a runtime failure into the error
/// tuple under that resolved mode. Root and tree keep their own
/// parsing, descriptor lookup, and dispatch; only this orchestration
/// sequence is shared.
#[cfg(feature = "tokio")]
pub(crate) fn execute_tokio_full_with<F>(
    flavor: TokioFlavor,
    result: Result<ParseOutcome, CommandError>,
    per_call_mode: Option<OutputMode>,
    machine_disabled: impl FnOnce(&Invocation) -> bool,
    selected: impl FnOnce(Invocation) -> F,
) -> ExecOutcome
where
    F: Future<Output = ExecOutcome>,
{
    match unwrap_invoke(result) {
        Err(pair) => pair,
        Ok(input) => {
            let output_mode = resolve_output_mode(per_call_mode, &input, machine_disabled(&input));
            match block_on_tokio(flavor, || {
                execute_full_async(Ok(ParseOutcome::Invoke(input)), selected)
            }) {
                Ok(outcome) => outcome,
                Err(error) => (Err(error), Vec::new(), output_mode, Vec::new()),
            }
        }
    }
}
