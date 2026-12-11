//! Declaratively composed root executors: synchronous, caller-polled
//! asynchronous, and framework-owned Tokio paths for a standalone root.

use super::*;

/// Parses and executes a declaratively composed root without an async runtime.
///
/// The plain executor discards secondary after/finally failures;
/// the crate-internal `execute_root_full` retains them. The application
/// process paths use the `_full` form.
#[doc(hidden)]
pub fn execute_root<D, I, T>(
    root: &RootApplication<D>,
    version: Option<&str>,
    args: I,
) -> Result<SyncOutcome, CommandError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    // Secondary after/finally failures (#209).
    let (primary, _secondary, _mode, diagnostics) = execute_root_full(root, version, None, args);
    surface_dropped_diagnostics(&mut std::io::stderr().lock(), &diagnostics);
    primary
}

/// Like [`execute_root`], but also retains secondary after/finally
/// failures in deterministic execution order (after failures in reverse
/// registration order, then finally failures in reverse registration
/// order) alongside the preserved primary outcome.
pub(crate) fn execute_root_full<D, I, T>(
    root: &RootApplication<D>,
    version: Option<&str>,
    per_call_mode: Option<OutputMode>,
    args: I,
) -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
    Vec<MachineDiagnostic>,
)
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    // Secondary after/finally failures (#209).
    execute_full(
        Parser::root(root).and_then(|parser| parse(parser, version, args)),
        |input| {
            let mut context = generated_invocation_context(root.name(), input, ExecutionMode::Sync);
            let descriptor = root_descriptor(root);
            let output_mode = resolve_output_mode(
                per_call_mode,
                input,
                descriptor.metadata().machine_disabled(),
            );
            // Handler diagnostic capture (06.13): entered for the
            // whole synchronous dispatch when machine.
            let capture = DiagnosticCapture::for_mode(output_mode);
            let _capture_guard = capture.enter();
            let (result, secondary) = invoke(SyncDispatch {
                context: &mut context,
                input,
                globals: None,
                services: root.services(),
                hooks: root.hooks(),
                sync_adapter: descriptor.sync_adapter(),
                mode_rejection: None,
                output_mode,
            });
            (result, secondary, output_mode, capture.take())
        },
    )
}

/// Parses and asynchronously executes a declaratively composed root.
///
/// Help and version stay display-only: no handler is polled and no service
/// is constructed for them. An asynchronous leaf runs through its generated
/// async adapter; a synchronous leaf runs inline on the polling thread and
/// may block it. The framework starts no runtime and calls no `block_on`;
/// the caller polls the returned future.
#[doc(hidden)]
pub async fn execute_root_async<D, I, T>(
    root: &RootApplication<D>,
    version: Option<&str>,
    args: I,
) -> Result<SyncOutcome, CommandError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let (primary, _secondary, _mode, diagnostics) =
        execute_root_async_full(root, version, None, args).await;
    surface_dropped_diagnostics(&mut std::io::stderr().lock(), &diagnostics);
    primary
}

/// Like [`execute_root_async`], but also retains secondary after/finally
/// failures in deterministic execution order alongside the preserved
/// primary outcome. The plain executor above discards them.
pub(crate) async fn execute_root_async_full<D, I, T>(
    root: &RootApplication<D>,
    version: Option<&str>,
    per_call_mode: Option<OutputMode>,
    args: I,
) -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
    Vec<MachineDiagnostic>,
)
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    // Secondary after/finally failures (#209).
    match Parser::root(root).and_then(|parser| parse(parser, version, args)) {
        Err(error) => (Err(error), Vec::new(), OutputMode::Text, Vec::new()),
        Ok(ParseOutcome::Help(text) | ParseOutcome::Version(text)) => (
            Ok(SyncOutcome::Display(text)),
            Vec::new(),
            OutputMode::Text,
            Vec::new(),
        ),
        Ok(ParseOutcome::Invoke(input)) => {
            let mut context =
                generated_invocation_context(root.name(), &input, ExecutionMode::Async);
            let descriptor = root_descriptor(root);
            let output_mode = resolve_output_mode(
                per_call_mode,
                &input,
                descriptor.metadata().machine_disabled(),
            );
            // Handler diagnostic capture (06.13): entered per poll
            // segment by the wrapper future when machine.
            let capture = DiagnosticCapture::for_mode(output_mode);
            let (result, secondary) = DiagnosticCaptureFuture::new(
                capture.clone(),
                invoke_async(AsyncDispatch {
                    context: &mut context,
                    input: &input,
                    globals: None,
                    services: root.services(),
                    hooks: root.hooks(),
                    sync_adapter: descriptor.sync_adapter(),
                    async_adapter: descriptor.async_adapter(),
                    output_mode,
                }),
            )
            .await;
            (result, secondary, output_mode, capture.take())
        }
    }
}

/// Parses and runs a root on a framework-owned Tokio runtime.
///
/// The flavor is the one declared before running (see
/// [`TokioFlavor`]); parsing runs first, so help and version return display
/// text without starting a runtime or polling a handler. An invocation is
/// driven with `block_on` on a runtime built for this call and dropped when
/// it returns; see [`block_on_tokio`] for the nested-runtime refusal.
#[cfg(feature = "tokio")]
#[doc(hidden)]
pub fn execute_root_tokio<D, I, T>(
    root: &RootApplication<D>,
    version: Option<&str>,
    args: I,
) -> Result<SyncOutcome, CommandError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let (primary, _secondary, _mode, diagnostics) =
        execute_root_tokio_full(root, version, None, args);
    surface_dropped_diagnostics(&mut std::io::stderr().lock(), &diagnostics);
    primary
}

/// Like [`execute_root_tokio`], but also retains secondary after/finally
/// failures in deterministic execution order alongside the preserved
/// primary outcome. The plain executor above discards them.
#[cfg(feature = "tokio")]
pub(crate) fn execute_root_tokio_full<D, I, T>(
    root: &RootApplication<D>,
    version: Option<&str>,
    per_call_mode: Option<OutputMode>,
    args: I,
) -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
    Vec<MachineDiagnostic>,
)
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    // Secondary after/finally failures (#209).
    match Parser::root(root).and_then(|parser| parse(parser, version, args)) {
        Err(error) => (Err(error), Vec::new(), OutputMode::Text, Vec::new()),
        Ok(ParseOutcome::Help(text) | ParseOutcome::Version(text)) => (
            Ok(SyncOutcome::Display(text)),
            Vec::new(),
            OutputMode::Text,
            Vec::new(),
        ),
        Ok(ParseOutcome::Invoke(input)) => {
            let mut context =
                generated_invocation_context(root.name(), &input, ExecutionMode::Async);
            let descriptor = root_descriptor(root);
            let output_mode = resolve_output_mode(
                per_call_mode,
                &input,
                descriptor.metadata().machine_disabled(),
            );
            // Handler diagnostic capture (06.13): entered per poll
            // segment by the wrapper future when machine.
            let capture = DiagnosticCapture::for_mode(output_mode);
            match block_on_tokio(root.tokio_flavor(), || {
                DiagnosticCaptureFuture::new(
                    capture.clone(),
                    invoke_async(AsyncDispatch {
                        context: &mut context,
                        input: &input,
                        globals: None,
                        services: root.services(),
                        hooks: root.hooks(),
                        sync_adapter: descriptor.sync_adapter(),
                        async_adapter: descriptor.async_adapter(),
                        output_mode,
                    }),
                )
            }) {
                Ok((result, secondary)) => (result, secondary, output_mode, capture.take()),
                Err(error) => (Err(error), Vec::new(), output_mode, capture.take()),
            }
        }
    }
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
