//! Generated-code ABI: adapter shapes, output-mode resolution, and the
//! invocation-context constructor generated adapters compile against.

use std::any::Any;
use std::future::Future;
use std::pin::Pin;

use crate::core_contracts::ApplicationIdentity;
use crate::core_contracts::command::ExecutionMode;
use crate::core_contracts::error::CommandError;
use crate::core_contracts::lifecycle::{CancellationToken, ExecutionContext, LifecyclePhase};
use crate::output::OutputMode;
use crate::parser::Invocation;
use coconsole_container::{FrozenServices, ResolveError};

/// Tokio runtime flavor selected declaratively before running.
///
/// `CurrentThread` is the default flavor `run_tokio` builds;
/// `MultiThread` is the explicit opt-in selected on the application
/// draft or through a composed setter before execution begins. The tag
/// is a plain value with no Tokio dependency of its
/// own; the draft field holding it exists only with the `tokio` feature,
/// so a synchronous build resolves no Tokio dependency because this
/// option exists.
#[cfg(feature = "tokio")]
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TokioFlavor {
    /// One-threaded runtime; the default.
    #[default]
    CurrentThread,
    /// Worker-pool runtime; requires the `tokio-multithread` feature.
    MultiThread,
}

/// Generated callback for a synchronous command.
///
/// The third argument is the application's frozen registry, present only when
/// the application supplied one; generated adapters resolve injected
/// parameters from it after CLI binding and before the handler runs. The
/// fourth argument is the invocation's cooperative cancellation token;
/// generated adapters hand it to handlers that declare `#[cancellation]`.
#[doc(hidden)]
pub type SyncAdapter = fn(
    &Invocation,
    Option<Box<dyn Any>>,
    Option<&FrozenServices>,
    CancellationToken,
    OutputMode,
) -> Result<Box<dyn Any>, CommandError>;

/// Generated callback for an asynchronous command.
///
/// The returned future borrows the invocation and the frozen registry for
/// the call's duration. Polling it is the caller's executor job: this
/// framework never polls it implicitly, starts no runtime, and calls no
/// `block_on`; synchronous handlers run inline and may block the polling
/// thread. Arguments mirror [`SyncAdapter`].
#[doc(hidden)]
pub type AsyncAdapter = for<'a> fn(
    &'a Invocation,
    Option<Box<dyn Any>>,
    Option<&'a FrozenServices>,
    CancellationToken,
    OutputMode,
) -> Pin<
    Box<dyn Future<Output = Result<Box<dyn Any>, CommandError>> + Send + 'a>,
>;

/// Resolves the output mode for one selected invocation: the command layer (`machine = false` on the leaf) wins over
/// the per-call layer, which wins over the reserved `--json` global
/// flag, which wins over the text default. The command check runs
/// before any feature gate, so a disabled leaf renders text even in a
/// build without the `json` feature.
pub(crate) fn resolve_output_mode(
    per_call_mode: Option<OutputMode>,
    input: &Invocation,
    machine_disabled: bool,
) -> OutputMode {
    if machine_disabled {
        OutputMode::Text
    } else if let Some(mode) = per_call_mode {
        mode
    } else if input.json_present() {
        OutputMode::Machine
    } else {
        OutputMode::Text
    }
}

/// Builds the invocation-scoped context for one selected leaf.
///
/// Dispatch calls this once per invocation, after parsing has selected a
/// leaf and before any adapter runs, so help/version display requests
/// never create one. The context owns the application identity, the
/// selected command path, and the mode selected for this invocation; its
/// capability snapshot marks asynchronous execution available exactly on
/// the asynchronous path. The starting phase is `Before`: the dispatcher
/// runs registered before hooks first and advances to `Handler` only once
/// every before hook has succeeded, so a failed before hook leaves the
/// context at `Before` and no handler runs. The value is released
/// when the invocation returns and is never shared between invocations.
#[doc(hidden)]
pub fn generated_invocation_context(
    name: &str,
    input: &Invocation,
    mode: ExecutionMode,
) -> ExecutionContext {
    let context = ExecutionContext::new(
        ApplicationIdentity::new(name),
        input.path().to_vec(),
        mode,
        LifecyclePhase::Before,
    );
    // When the application opted into signal bridging, the
    // installed handler cancels this invocation's token; a signal that
    // arrived before registration pre-cancels it here. No-op otherwise.
    #[cfg(feature = "signals")]
    crate::input::signals::register(&context.cancellation_token());
    context
}

/// Failure for a required injected parameter when no registry was supplied.
#[doc(hidden)]
pub fn missing_service_registry(service: &'static str) -> CommandError {
    CommandError::general(format!(
        "command requires service '{service}' but the application supplied no frozen service registry"
    ))
}

/// Rejects a synchronous handler whose injected dependencies reach an
/// async-only service, before any service in the invocation is constructed.
///
/// Without a frozen registry there is nothing to validate; the generated
/// resolution keeps reporting the missing registry as before.
#[doc(hidden)]
pub fn validate_sync_handler(
    services: Option<&FrozenServices>,
    handler: &'static str,
    roots: &[&'static str],
) -> Result<(), CommandError> {
    let Some(services) = services else {
        return Ok(());
    };
    services
        .validate_sync_handler(handler, roots)
        .map_err(|error| {
            CommandError::general(format!("invalid declared dependency graph: {error}"))
                .with_source(error)
        })
}

/// Maps a service resolution failure to a general command failure.
///
/// The rendered message is unchanged, and the resolution failure itself
/// becomes the command error's source, so a constructor failure (and its
/// own source chain, where the error type supports preserving it)
/// remains inspectable at the command boundary.
#[doc(hidden)]
pub fn resolve_service_error<E: std::error::Error + Send + Sync + 'static>(
    error: ResolveError<E>,
) -> CommandError {
    CommandError::general(format!("{error}")).with_source(error)
}

/// An execution result before applying the process output policy.
#[doc(hidden)]
#[derive(Debug)]
pub enum SyncOutcome {
    /// Help or version text; no handler was invoked.
    Display(String),
    /// The selected handler's return value, preserved for result normalization.
    Returned(Box<dyn Any>),
}
