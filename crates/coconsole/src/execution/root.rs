//! Declaratively composed root executors: synchronous, caller-polled
//! asynchronous, and framework-owned Tokio paths for a standalone root.

#[cfg(feature = "tokio")]
use super::abi::TokioFlavor;
use super::abi::{SyncOutcome, generated_invocation_context, resolve_output_mode};
#[cfg(feature = "tokio")]
use super::fold::unwrap_invoke;
use super::fold::{ExecOutcome, execute_full, execute_full_async, parse};
use crate::application::root_descriptor;
use crate::console::{DiagnosticCapture, DiagnosticCaptureFuture};
use crate::core_contracts::command::ExecutionMode;
use crate::dispatch::{AsyncDispatch, SyncDispatch, invoke, invoke_async};
use crate::output::OutputMode;
#[cfg(feature = "tokio")]
use crate::parser::ParseOutcome;
use crate::parser::{Invocation, Parser};
use std::ffi::OsString;

use crate::RootApplication;
use crate::core_contracts::error::CommandError;

/// Generate one plain (non-`_full`) root executor delegating to its
/// `_full` method counterpart, surfacing dropped diagnostics and
/// discarding secondary failures. The non-async arm also serves the
/// Tokio plain form (same signature and body; the caller passes the
/// `cfg` attribute in).
macro_rules! root_plain {
    ($(#[$attr:meta])* async fn $name:ident = $full:ident) => {
        $(#[$attr])*
        pub async fn $name<D, I, T>(
            root: &RootApplication<D>,
            version: Option<&str>,
            args: I,
        ) -> Result<SyncOutcome, CommandError>
        where
            I: IntoIterator<Item = T>,
            T: Into<OsString> + Clone,
        {
            super::fold::plain_result(root.$full(version, None, args).await)
        }
    };
    ($(#[$attr:meta])* fn $name:ident = $full:ident) => {
        $(#[$attr])*
        pub fn $name<D, I, T>(
            root: &RootApplication<D>,
            version: Option<&str>,
            args: I,
        ) -> Result<SyncOutcome, CommandError>
        where
            I: IntoIterator<Item = T>,
            T: Into<OsString> + Clone,
        {
            super::fold::plain_result(root.$full(version, None, args))
        }
    };
}

root_plain! {
 /// Parses and executes a declaratively composed root without an async runtime.
 ///
 /// The plain executor discards secondary after/finally failures;
 /// the crate-internal full form retains them. The application
 /// process paths use the full form.
    #[doc(hidden)]
    fn execute_root = execute_full
}

impl<D> RootApplication<D> {
    pub(crate) fn execute_full<I, T>(
        &self,
        version: Option<&str>,
        per_call_mode: Option<OutputMode>,
        args: I,
    ) -> ExecOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        execute_full(
            Parser::root(self).and_then(|parser| parse(parser, version, args)),
            |input| {
                let mut context =
                    generated_invocation_context(self.name(), input, ExecutionMode::Sync);
                let descriptor = root_descriptor(self);
                let output_mode = resolve_output_mode(
                    per_call_mode,
                    input,
                    descriptor.metadata().machine_disabled(),
                );
                // Handler diagnostic capture: entered for the
                // whole synchronous dispatch when machine.
                let capture = DiagnosticCapture::for_mode(output_mode);
                let _capture_guard = capture.enter();
                let (result, secondary) = invoke(SyncDispatch {
                    context: &mut context,
                    input,
                    globals: None,
                    services: self.services(),
                    hooks: self.hooks(),
                    sync_adapter: descriptor.sync_adapter(),
                    mode_rejection: None,
                    output_mode,
                });
                (result, secondary, output_mode, capture.take())
            },
        )
    }

    pub(crate) async fn execute_async_full<I, T>(
        &self,
        version: Option<&str>,
        per_call_mode: Option<OutputMode>,
        args: I,
    ) -> ExecOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        execute_full_async(
            Parser::root(self).and_then(|parser| parse(parser, version, args)),
            |input| async move { self.dispatch_async(&input, per_call_mode).await },
        )
        .await
    }

    #[cfg(feature = "tokio")]
    pub(crate) fn execute_tokio_full<I, T>(
        &self,
        version: Option<&str>,
        per_call_mode: Option<OutputMode>,
        args: I,
    ) -> ExecOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        execute_tokio_full_with(
            self.tokio_flavor(),
            Parser::root(self).and_then(|parser| parse(parser, version, args)),
            per_call_mode,
            |_input| root_descriptor(self).metadata().machine_disabled(),
            |input| async move { self.dispatch_async(&input, per_call_mode).await },
        )
    }

    async fn dispatch_async(
        &self,
        input: &Invocation,
        per_call_mode: Option<OutputMode>,
    ) -> ExecOutcome {
        let mut context = generated_invocation_context(self.name(), input, ExecutionMode::Async);
        let descriptor = root_descriptor(self);
        let output_mode = resolve_output_mode(
            per_call_mode,
            input,
            descriptor.metadata().machine_disabled(),
        );
        // Handler diagnostic capture: entered per poll
        // segment by the wrapper future when machine.
        let capture = DiagnosticCapture::for_mode(output_mode);
        let (result, secondary) = DiagnosticCaptureFuture::new(
            capture.clone(),
            invoke_async(AsyncDispatch {
                context: &mut context,
                input,
                globals: None,
                services: self.services(),
                hooks: self.hooks(),
                sync_adapter: descriptor.sync_adapter(),
                async_adapter: descriptor.async_adapter(),
                output_mode,
            }),
        )
        .await;
        (result, secondary, output_mode, capture.take())
    }
}

root_plain! {
 /// Parses and asynchronously executes a declaratively composed root.
 ///
 /// Help and version stay display-only: no handler is polled and no
 /// service is constructed for them. An asynchronous leaf runs
 /// through its generated async adapter; a synchronous leaf runs
 /// inline on the polling thread and may block it. The framework
 /// starts no runtime and calls no `block_on`; the caller polls the
 /// returned future.
    #[doc(hidden)]
    async fn execute_root_async = execute_async_full
}

root_plain! {
 /// Parses and runs a root on a framework-owned Tokio runtime.
 ///
 /// The flavor is the one declared before running (see
 /// [`TokioFlavor`]); parsing runs first, so help and version return
 /// display text without starting a runtime or polling a handler. An
 /// invocation is driven with `block_on` on a runtime built for this
 /// call and dropped when it returns; see [`block_on_tokio`] for the
 /// nested-runtime refusal.
    #[cfg(feature = "tokio")]
    #[doc(hidden)]
    fn execute_root_tokio = execute_tokio_full
}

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
pub(super) fn execute_tokio_full_with<F>(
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
