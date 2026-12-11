//! Execution through generated command descriptors: the synchronous path,
//! the caller-polled asynchronous path, and — behind the `tokio` feature —
//! the framework-owned runtime entry (`current_thread` by default,
//! `multi_thread` only through the declarative opt-in before running).

use std::{any::Any, ffi::OsString, future::Future, pin::Pin};

use coconsole_container::{FrozenServices, ResolveError};
use coconsole_core::{
    ApplicationIdentity,
    capability::{Capability, CapabilityBoundary},
    command::ExecutionMode,
    error::CommandError,
    lifecycle::{
        Authorization, CancellationToken, ExecutionContext, LifecyclePhase, Plan, PlannedDecision,
        PlannedOutcome, SecondaryFailure, confirmation_declined, planned_decision,
    },
    metadata::PublicInput,
};

use crate::{
    CommandSet, HookSet, RootApplication,
    application::root_descriptor,
    dispatch::{AsyncDispatch, SyncDispatch, invoke, invoke_async},
    parser::{Invocation, ParseOutcome, Parser},
    text_output::OutputMode,
};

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

/// Resolves the output mode for one selected invocation (SPEC-16,
/// #20): the command layer (`machine = false` on the leaf) wins over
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
        vec![CapabilityBoundary::new(
            Capability::Async,
            mode.async_availability(),
        )],
        LifecyclePhase::Before,
    );
    // When the application opted into signal bridging (#212), the
    // installed handler cancels this invocation's token; a signal that
    // arrived before registration pre-cancels it here. No-op otherwise.
    #[cfg(feature = "signals")]
    crate::signals::register(&context.cancellation_token());
    context
}

/// Confirmation callback for [`run_planned`]: asked with the prepared
/// plan, returns whether application may proceed.
pub type Confirmer<'a, P> = dyn FnMut(&P) -> Result<bool, CommandError> + 'a;

/// Runs one planned command through the runtime-owned pipeline: prepares an immutable plan,
/// authorizes it, then simulates or applies.
///
/// The pipeline owns the order and the policy; the closures own only the domain work:
/// - `prepare` runs first and must not mutate domain state — its failure is the outcome,
///   and nothing else runs.
/// - The core gate ([`planned_decision`]) decides from `authorization`. A dry run returns
///   `Simulated(simulate(&plan))` without evaluating protection or confirmation and without
///   applying — simulation has no domain side effects because apply never runs. A protection
///   error rejects the plan next; force never bypasses it.
/// - A plan that requires confirmation without it asks `confirm` when interaction is available:
///   no confirmer, a confirmer failure, or a declined prompt fails closed — nothing applies.
/// - Otherwise `apply` consumes the plan by value and receives the `authorization`, so force and
///   confirmed reach the domain's own conflict policy as inputs, never as handler-decided gates.
///
/// A handler declares `--dry-run`, `--yes`, and `--force` as ordinary flags, builds the
/// [`Authorization`] from them, and passes its prepare/simulate/apply steps here; the phase checks
/// happen inside dispatch exactly as for any handler. This pipeline is synchronous: an asynchronous
/// planned command composes the same core gate with its own awaited steps instead of calling this
/// function. Failures from any closure propagate verbatim as the primary outcome.
pub fn run_planned<P, S, T>(
    authorization: Authorization,
    prepare: impl FnOnce() -> Result<P, CommandError>,
    simulate: impl FnOnce(&P) -> Result<S, CommandError>,
    apply: impl FnOnce(P, Authorization) -> Result<T, CommandError>,
    confirm: Option<&mut Confirmer<'_, P>>,
) -> Result<PlannedOutcome<T, S>, CommandError>
where
    P: Plan,
{
    // Runtime-owned planned pipeline (#224).
    let plan = prepare()?;
    match planned_decision(&plan, authorization)? {
        PlannedDecision::Simulate => Ok(PlannedOutcome::Simulated(simulate(&plan)?)),
        PlannedDecision::ConfirmationRequired => {
            let Some(confirmer) = confirm else {
                return Err(CommandError::general(
                    "confirmation required but no confirmer is available",
                ));
            };
            if !confirmer(&plan)? {
                return Err(confirmation_declined());
            }
            Ok(PlannedOutcome::Applied(apply(plan, authorization)?))
        }
        PlannedDecision::Apply => Ok(PlannedOutcome::Applied(apply(plan, authorization)?)),
    }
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

/// Opaque application flag declaration produced by a flag-only `Args` derive.
#[doc(hidden)]
#[derive(Debug)]
pub struct GlobalFlags {
    pub(crate) inputs: &'static [PublicInput<'static>],
    pub(crate) bind: fn(&Invocation) -> Result<Box<dyn Any>, CommandError>,
}

/// Pairs the generated flag metadata and its typed binder.
#[doc(hidden)]
pub const fn generated_globals(
    inputs: &'static [PublicInput<'static>],
    bind: fn(&Invocation) -> Result<Box<dyn Any>, CommandError>,
) -> GlobalFlags {
    GlobalFlags { inputs, bind }
}

/// Moves the opted-in global group into the selected handler.
#[doc(hidden)]
pub fn take_globals<T: 'static>(value: Option<Box<dyn Any>>) -> Result<T, CommandError> {
    let value = value.ok_or_else(|| {
        CommandError::general("command requires a declared application flag group")
    })?;
    value.downcast::<T>().map(|typed| *typed).map_err(|_| {
        CommandError::general("command declares a different #[globals] type than the application")
    })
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
    execute_root_full(root, version, None, args).0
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
            (result, secondary, output_mode)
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
    execute_root_async_full(root, version, None, args).await.0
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
)
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    // Secondary after/finally failures (#209).
    match Parser::root(root).and_then(|parser| parse(parser, version, args)) {
        Err(error) => (Err(error), Vec::new(), OutputMode::Text),
        Ok(ParseOutcome::Help(text) | ParseOutcome::Version(text)) => {
            (Ok(SyncOutcome::Display(text)), Vec::new(), OutputMode::Text)
        }
        Ok(ParseOutcome::Invoke(input)) => {
            let mut context =
                generated_invocation_context(root.name(), &input, ExecutionMode::Async);
            let descriptor = root_descriptor(root);
            let output_mode = resolve_output_mode(
                per_call_mode,
                &input,
                descriptor.metadata().machine_disabled(),
            );
            let (result, secondary) = invoke_async(AsyncDispatch {
                context: &mut context,
                input: &input,
                globals: None,
                services: root.services(),
                hooks: root.hooks(),
                sync_adapter: descriptor.sync_adapter(),
                async_adapter: descriptor.async_adapter(),
                output_mode,
            })
            .await;
            (result, secondary, output_mode)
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
    execute_root_tokio_full(root, version, None, args).0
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
)
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    // Secondary after/finally failures (#209).
    match Parser::root(root).and_then(|parser| parse(parser, version, args)) {
        Err(error) => (Err(error), Vec::new(), OutputMode::Text),
        Ok(ParseOutcome::Help(text) | ParseOutcome::Version(text)) => {
            (Ok(SyncOutcome::Display(text)), Vec::new(), OutputMode::Text)
        }
        Ok(ParseOutcome::Invoke(input)) => {
            let mut context =
                generated_invocation_context(root.name(), &input, ExecutionMode::Async);
            let descriptor = root_descriptor(root);
            let output_mode = resolve_output_mode(
                per_call_mode,
                &input,
                descriptor.metadata().machine_disabled(),
            );
            match block_on_tokio(root.tokio_flavor(), || {
                invoke_async(AsyncDispatch {
                    context: &mut context,
                    input: &input,
                    globals: None,
                    services: root.services(),
                    hooks: root.hooks(),
                    sync_adapter: descriptor.sync_adapter(),
                    async_adapter: descriptor.async_adapter(),
                    output_mode,
                })
            }) {
                Ok((result, secondary)) => (result, secondary, output_mode),
                Err(error) => (Err(error), Vec::new(), output_mode),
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
fn block_on_tokio<F>(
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

/// Parses and executes a leaf in the explicitly registered command hierarchy.
#[doc(hidden)]
pub fn execute_nested<I, T>(
    name: &str,
    commands: &CommandSet,
    globals: &'static [PublicInput<'static>],
    services: Option<&FrozenServices>,
    hooks: Option<&HookSet>,
    version: Option<&str>,
    args: I,
) -> Result<SyncOutcome, CommandError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    execute_nested_full(
        name, commands, globals, services, hooks, version, None, args,
    )
    .0
}

/// Like [`execute_nested`], but also retains secondary after/finally
/// failures in deterministic execution order alongside the preserved
/// primary outcome. The plain executor above discards them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_nested_full<I, T>(
    name: &str,
    commands: &CommandSet,
    globals: &'static [PublicInput<'static>],
    services: Option<&FrozenServices>,
    hooks: Option<&HookSet>,
    version: Option<&str>,
    per_call_mode: Option<OutputMode>,
    args: I,
) -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
)
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    // Secondary after/finally failures (#209).
    execute_command_tree_full(
        name,
        commands,
        globals,
        None,
        services,
        hooks,
        version,
        per_call_mode,
        args,
    )
}

/// Parses and asynchronously executes a leaf in the registered command
/// hierarchy under the caller's executor; see [`execute_root_async`].
#[doc(hidden)]
pub async fn execute_nested_async<I, T>(
    name: &str,
    commands: &CommandSet,
    globals: &'static [PublicInput<'static>],
    services: Option<&FrozenServices>,
    hooks: Option<&HookSet>,
    version: Option<&str>,
    args: I,
) -> Result<SyncOutcome, CommandError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    execute_nested_async_full(
        name, commands, globals, services, hooks, version, None, args,
    )
    .await
    .0
}

/// Like [`execute_nested_async`], but also retains secondary
/// after/finally failures in deterministic execution order alongside the
/// preserved primary outcome. The plain executor above discards
/// them.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn execute_nested_async_full<I, T>(
    name: &str,
    commands: &CommandSet,
    globals: &'static [PublicInput<'static>],
    services: Option<&FrozenServices>,
    hooks: Option<&HookSet>,
    version: Option<&str>,
    per_call_mode: Option<OutputMode>,
    args: I,
) -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
)
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    // Secondary after/finally failures (#209).
    execute_command_tree_async_full(
        name,
        commands,
        globals,
        None,
        services,
        hooks,
        version,
        per_call_mode,
        args,
    )
    .await
}

/// Parses and runs a leaf of the registered hierarchy on a framework-owned
/// Tokio runtime of the declared flavor; see [`execute_root_tokio`].
#[cfg(feature = "tokio")]
#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub fn execute_nested_tokio<I, T>(
    name: &str,
    commands: &CommandSet,
    globals: &'static [PublicInput<'static>],
    services: Option<&FrozenServices>,
    hooks: Option<&HookSet>,
    version: Option<&str>,
    flavor: TokioFlavor,
    args: I,
) -> Result<SyncOutcome, CommandError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    // Mirrors `execute_nested` plus the flavor; the hidden ABI stays (#310).
    execute_nested_tokio_full(
        name, commands, globals, services, hooks, version, flavor, None, args,
    )
    .0
}

/// Like [`execute_nested_tokio`], but also retains secondary
/// after/finally failures in deterministic execution order alongside the
/// preserved primary outcome. The plain executor above discards
/// them.
#[cfg(feature = "tokio")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_nested_tokio_full<I, T>(
    name: &str,
    commands: &CommandSet,
    globals: &'static [PublicInput<'static>],
    services: Option<&FrozenServices>,
    hooks: Option<&HookSet>,
    version: Option<&str>,
    flavor: TokioFlavor,
    per_call_mode: Option<OutputMode>,
    args: I,
) -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
)
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    // Secondary after/finally failures (#209).
    execute_command_tree_tokio_full(
        name,
        commands,
        globals,
        None,
        services,
        hooks,
        version,
        flavor,
        per_call_mode,
        args,
    )
}

// Parameters mirror the synchronous/asynchronous tree executors; the
// flavor is the only addition this path needs.
#[cfg(feature = "tokio")]
#[allow(clippy::too_many_arguments)]
fn execute_command_tree_tokio_full<I, T>(
    name: &str,
    commands: &CommandSet,
    inputs: &'static [PublicInput<'static>],
    globals: Option<&GlobalFlags>,
    services: Option<&FrozenServices>,
    hooks: Option<&HookSet>,
    version: Option<&str>,
    flavor: TokioFlavor,
    per_call_mode: Option<OutputMode>,
    args: I,
) -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
)
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    match Parser::nested(name, commands, inputs).and_then(|parser| parse(parser, version, args)) {
        Err(error) => (Err(error), Vec::new(), OutputMode::Text),
        Ok(ParseOutcome::Help(text) | ParseOutcome::Version(text)) => {
            (Ok(SyncOutcome::Display(text)), Vec::new(), OutputMode::Text)
        }
        Ok(ParseOutcome::Invoke(input)) => {
            match block_on_tokio(flavor, || async move {
                let Some(command) = commands.leaf(input.path(), |_| {}) else {
                    return missing_descriptor();
                };
                let output_mode =
                    resolve_output_mode(per_call_mode, &input, command.metadata.machine_disabled());
                let mut context = generated_invocation_context(name, &input, ExecutionMode::Async);
                let (result, secondary) = invoke_async(AsyncDispatch {
                    context: &mut context,
                    input: &input,
                    globals,
                    services,
                    hooks,
                    sync_adapter: command.adapter,
                    async_adapter: command.async_adapter,
                    output_mode,
                })
                .await;
                (result, secondary, output_mode)
            }) {
                Ok(triple) => triple,
                Err(error) => (Err(error), Vec::new(), OutputMode::Text),
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_application_full<I, T>(
    name: &str,
    commands: &CommandSet,
    globals: Option<&GlobalFlags>,
    services: Option<&FrozenServices>,
    hooks: Option<&HookSet>,
    version: Option<&str>,
    per_call_mode: Option<OutputMode>,
    args: I,
) -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
)
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let inputs = globals.map_or(&[][..], |group| group.inputs);
    execute_command_tree_full(
        name,
        commands,
        inputs,
        globals,
        services,
        hooks,
        version,
        per_call_mode,
        args,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn execute_application_async_full<I, T>(
    name: &str,
    commands: &CommandSet,
    globals: Option<&GlobalFlags>,
    services: Option<&FrozenServices>,
    hooks: Option<&HookSet>,
    version: Option<&str>,
    per_call_mode: Option<OutputMode>,
    args: I,
) -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
)
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let inputs = globals.map_or(&[][..], |group| group.inputs);
    execute_command_tree_async_full(
        name,
        commands,
        inputs,
        globals,
        services,
        hooks,
        version,
        per_call_mode,
        args,
    )
    .await
}

#[cfg(feature = "tokio")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_application_tokio_full<I, T>(
    name: &str,
    commands: &CommandSet,
    globals: Option<&GlobalFlags>,
    services: Option<&FrozenServices>,
    hooks: Option<&HookSet>,
    version: Option<&str>,
    flavor: TokioFlavor,
    per_call_mode: Option<OutputMode>,
    args: I,
) -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
)
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let inputs = globals.map_or(&[][..], |group| group.inputs);
    execute_command_tree_tokio_full(
        name,
        commands,
        inputs,
        globals,
        services,
        hooks,
        version,
        flavor,
        per_call_mode,
        args,
    )
}

// Parameters mirror the asynchronous tree executor; the hooks set is the
// only addition this path needs.
#[allow(clippy::too_many_arguments)]
fn execute_command_tree_full<I, T>(
    name: &str,
    commands: &CommandSet,
    inputs: &'static [PublicInput<'static>],
    globals: Option<&GlobalFlags>,
    services: Option<&FrozenServices>,
    hooks: Option<&HookSet>,
    version: Option<&str>,
    per_call_mode: Option<OutputMode>,
    args: I,
) -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
)
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    execute_full(
        Parser::nested(name, commands, inputs).and_then(|parser| parse(parser, version, args)),
        |input| {
            let Some(command) = commands.leaf(input.path(), |_| {}) else {
                return missing_descriptor();
            };
            let output_mode =
                resolve_output_mode(per_call_mode, input, command.metadata.machine_disabled());
            let mut context = generated_invocation_context(name, input, ExecutionMode::Sync);
            // Name the leaf (and async handler)
            // in the sync rejection instead of the generic message.
            // Async-dependency naming needs dep metadata handlers do
            // not carry yet; sync handlers with async deps already get
            // the named precheck error inside their generated adapter.
            let mode_rejection = if command.adapter.is_none() {
                let leaf_name = command.metadata.identity().effective_name();
                let leaf = leaf_name.as_ref();
                let handler_part = command.async_adapter.map_or("", |_| " (async handler)");
                Some(format!(
                    "command `{leaf}`{handler_part} requires an async execution path beyond the minimal sync executor"
                ))
            } else {
                None
            };
            let (result, secondary) = invoke(SyncDispatch {
                context: &mut context,
                input,
                globals,
                services,
                hooks,
                sync_adapter: command.adapter,
                mode_rejection,
                output_mode,
            });
            (result, secondary, output_mode)
        },
    )
}

fn parse<I, T>(parser: Parser, version: Option<&str>, args: I) -> Result<ParseOutcome, CommandError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    match version {
        Some(version) => parser.with_version(version).parse(args),
        None => parser.parse(args),
    }
}

fn missing_descriptor() -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
) {
    (
        Err(CommandError::general("missing selected command descriptor")),
        Vec::new(),
        OutputMode::Text,
    )
}

/// Folds a parse result into the `(primary, secondary, mode)` triple
/// every `_full` executor returns: parse failures and help/version
/// carry no secondary failures and resolve text (display text renders
/// verbatim under every mode); only dispatch into a selected leaf can
/// produce secondaries or a resolved machine mode.
fn execute_full(
    result: Result<ParseOutcome, CommandError>,
    selected: impl FnOnce(
        &Invocation,
    ) -> (
        Result<SyncOutcome, CommandError>,
        Vec<SecondaryFailure>,
        OutputMode,
    ),
) -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
) {
    // Secondary failures (#209).
    match result {
        Err(error) => (Err(error), Vec::new(), OutputMode::Text),
        Ok(ParseOutcome::Help(text) | ParseOutcome::Version(text)) => {
            (Ok(SyncOutcome::Display(text)), Vec::new(), OutputMode::Text)
        }
        Ok(ParseOutcome::Invoke(input)) => selected(&input),
    }
}

// Parameters mirror the synchronous tree executor; the hooks set is the
// only addition this path needs.
#[allow(clippy::too_many_arguments)]
async fn execute_command_tree_async_full<I, T>(
    name: &str,
    commands: &CommandSet,
    inputs: &'static [PublicInput<'static>],
    globals: Option<&GlobalFlags>,
    services: Option<&FrozenServices>,
    hooks: Option<&HookSet>,
    version: Option<&str>,
    per_call_mode: Option<OutputMode>,
    args: I,
) -> (
    Result<SyncOutcome, CommandError>,
    Vec<SecondaryFailure>,
    OutputMode,
)
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    match Parser::nested(name, commands, inputs).and_then(|parser| parse(parser, version, args)) {
        Err(error) => (Err(error), Vec::new(), OutputMode::Text),
        Ok(ParseOutcome::Help(text) | ParseOutcome::Version(text)) => {
            (Ok(SyncOutcome::Display(text)), Vec::new(), OutputMode::Text)
        }
        Ok(ParseOutcome::Invoke(input)) => {
            let Some(command) = commands.leaf(input.path(), |_| {}) else {
                return missing_descriptor();
            };
            let output_mode =
                resolve_output_mode(per_call_mode, &input, command.metadata.machine_disabled());
            let mut context = generated_invocation_context(name, &input, ExecutionMode::Async);
            let (result, secondary) = invoke_async(AsyncDispatch {
                context: &mut context,
                input: &input,
                globals,
                services,
                hooks,
                sync_adapter: command.adapter,
                async_adapter: command.async_adapter,
                output_mode,
            })
            .await;
            (result, secondary, output_mode)
        }
    }
}

#[cfg(test)]
mod tests;
