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
    console::{DiagnosticCapture, DiagnosticCaptureFuture, surface_dropped_diagnostics},
    dispatch::{AsyncDispatch, SyncDispatch, invoke, invoke_async},
    machine_error::MachineDiagnostic,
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

mod root;

#[cfg(feature = "tokio")]
use root::block_on_tokio;
#[cfg(feature = "tokio")]
pub use root::execute_root_tokio;
pub use root::{execute_root, execute_root_async};

/// Execution parameters shared by the registered-hierarchy executors:
/// the plain, tree, and application entry points all delegate here so
/// the parameter list exists once.
pub(crate) struct TreeExec<'a> {
    name: &'a str,
    commands: &'a CommandSet,
    inputs: &'static [PublicInput<'static>],
    globals: Option<&'a GlobalFlags>,
    services: Option<&'a FrozenServices>,
    hooks: Option<&'a HookSet>,
    version: Option<&'a str>,
    per_call_mode: Option<OutputMode>,
}

impl<'a> TreeExec<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        name: &'a str,
        commands: &'a CommandSet,
        inputs: &'static [PublicInput<'static>],
        globals: Option<&'a GlobalFlags>,
        services: Option<&'a FrozenServices>,
        hooks: Option<&'a HookSet>,
        version: Option<&'a str>,
        per_call_mode: Option<OutputMode>,
    ) -> Self {
        Self {
            name,
            commands,
            inputs,
            globals,
            services,
            hooks,
            version,
            per_call_mode,
        }
    }

    /// Application form: declared globals derive the input list.
    pub(crate) fn application(
        name: &'a str,
        commands: &'a CommandSet,
        globals: Option<&'a GlobalFlags>,
        services: Option<&'a FrozenServices>,
        hooks: Option<&'a HookSet>,
        version: Option<&'a str>,
        per_call_mode: Option<OutputMode>,
    ) -> Self {
        let inputs = globals.map_or(&[][..], |group| group.inputs);
        Self::new(
            name,
            commands,
            inputs,
            globals,
            services,
            hooks,
            version,
            per_call_mode,
        )
    }

    pub(crate) fn exec_sync<I, T>(self, args: I) -> ExecOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        execute_full(
            Parser::nested(self.name, self.commands, self.inputs)
                .and_then(|parser| parse(parser, self.version, args)),
            |input| {
                let Some(command) = self.commands.leaf(input.path(), |_| {}) else {
                    return missing_descriptor();
                };
                let output_mode = resolve_output_mode(
                    self.per_call_mode,
                    input,
                    command.metadata.machine_disabled(),
                );
                let mut context =
                    generated_invocation_context(self.name, input, ExecutionMode::Sync);
                // Name the leaf (and async handler) in the sync rejection
                // instead of the generic message.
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
                // Handler diagnostic capture (06.13): entered for the
                // whole synchronous dispatch when machine; the guard
                // exits on drop, including unwinding.
                let capture = DiagnosticCapture::for_mode(output_mode);
                let _capture_guard = capture.enter();
                let (result, secondary) = invoke(SyncDispatch {
                    context: &mut context,
                    input,
                    globals: self.globals,
                    services: self.services,
                    hooks: self.hooks,
                    sync_adapter: command.adapter,
                    mode_rejection,
                    output_mode,
                });
                (result, secondary, output_mode, capture.take())
            },
        )
    }

    pub(crate) async fn exec_async<I, T>(self, args: I) -> ExecOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        execute_full_async(
            Parser::nested(self.name, self.commands, self.inputs)
                .and_then(|parser| parse(parser, self.version, args)),
            |input| {
                Box::pin(async move {
                    invoke_tree_async(
                        self.name,
                        self.commands,
                        &input,
                        self.globals,
                        self.services,
                        self.hooks,
                        self.per_call_mode,
                    )
                    .await
                })
            },
        )
        .await
    }

    #[cfg(feature = "tokio")]
    pub(crate) fn exec_tokio<I, T>(self, flavor: TokioFlavor, args: I) -> ExecOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        match unwrap_invoke(
            Parser::nested(self.name, self.commands, self.inputs)
                .and_then(|parser| parse(parser, self.version, args)),
        ) {
            Err(pair) => pair,
            Ok(input) => {
                match block_on_tokio(flavor, || {
                    execute_full_async(Ok(ParseOutcome::Invoke(input)), |input| {
                        Box::pin(async move {
                            invoke_tree_async(
                                self.name,
                                self.commands,
                                &input,
                                self.globals,
                                self.services,
                                self.hooks,
                                self.per_call_mode,
                            )
                            .await
                        })
                    })
                }) {
                    Ok(outcome) => outcome,
                    Err(error) => (Err(error), Vec::new(), OutputMode::Text, Vec::new()),
                }
            }
        }
    }
}

async fn invoke_tree_async(
    name: &str,
    commands: &CommandSet,
    input: &Invocation,
    globals: Option<&GlobalFlags>,
    services: Option<&FrozenServices>,
    hooks: Option<&HookSet>,
    per_call_mode: Option<OutputMode>,
) -> ExecOutcome {
    let Some(command) = commands.leaf(input.path(), |_| {}) else {
        return missing_descriptor();
    };
    let output_mode =
        resolve_output_mode(per_call_mode, input, command.metadata.machine_disabled());
    let mut context = generated_invocation_context(name, input, ExecutionMode::Async);
    // Handler diagnostic capture (06.13): entered per poll segment by
    // the wrapper future when machine.
    let capture = DiagnosticCapture::for_mode(output_mode);
    let (result, secondary) = DiagnosticCaptureFuture::new(
        capture.clone(),
        invoke_async(AsyncDispatch {
            context: &mut context,
            input,
            globals,
            services,
            hooks,
            sync_adapter: command.adapter,
            async_adapter: command.async_adapter,
            output_mode,
        }),
    )
    .await;
    (result, secondary, output_mode, capture.take())
}

/// Generate one plain nested executor delegating to [`TreeExec`] and
/// surfacing any dropped diagnostics on stderr like the handwritten
/// forms did.
macro_rules! nested_plain {
    (sync { $(#[$a:meta])* $pn:ident }) => {
        $(#[$a])*
        pub fn $pn<I, T>(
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
            let (primary, _secondary, _mode, diagnostics) =
                TreeExec::new(name, commands, globals, None, services, hooks, version, None)
                    .exec_sync(args);
            surface_dropped_diagnostics(&mut std::io::stderr().lock(), &diagnostics);
            primary
        }
    };
    (async { $(#[$a:meta])* $pn:ident }) => {
        $(#[$a])*
        pub async fn $pn<I, T>(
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
            let (primary, _secondary, _mode, diagnostics) =
                TreeExec::new(name, commands, globals, None, services, hooks, version, None)
                    .exec_async(args)
                    .await;
            surface_dropped_diagnostics(&mut std::io::stderr().lock(), &diagnostics);
            primary
        }
    };
    (tokio { $(#[$a:meta])* $pn:ident }) => {
        $(#[$a])*
        pub fn $pn<I, T>(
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
            let (primary, _secondary, _mode, diagnostics) =
                TreeExec::new(name, commands, globals, None, services, hooks, version, None)
                    .exec_tokio(flavor, args);
            surface_dropped_diagnostics(&mut std::io::stderr().lock(), &diagnostics);
            primary
        }
    };
}

nested_plain! {
    sync {
        /// Parses and executes a leaf in the explicitly registered command hierarchy.
        #[doc(hidden)]
        execute_nested
    }
}

nested_plain! {
    async {
        /// Parses and asynchronously executes a leaf in the registered command
        /// hierarchy under the caller's executor; see [`execute_root_async`].
        #[doc(hidden)]
        execute_nested_async
    }
}

nested_plain! {
    tokio {
        /// Parses and runs a leaf of the registered hierarchy on a framework-owned
        /// Tokio runtime of the declared flavor; see [`execute_root_tokio`].
        #[cfg(feature = "tokio")]
        #[doc(hidden)]
        #[allow(clippy::too_many_arguments)]
        execute_nested_tokio
    }
}

// Parameters mirror the synchronous/asynchronous tree executors; the
// flavor is the only addition this path needs.

// Parameters mirror the asynchronous tree executor; the hooks set is the
// only addition this path needs.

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
    Vec<MachineDiagnostic>,
) {
    (
        Err(CommandError::general("missing selected command descriptor")),
        Vec::new(),
        OutputMode::Text,
        Vec::new(),
    )
}

/// Folds a parse result into the `(primary, secondary, mode,
/// diagnostics)` tuple every `_full` executor returns: parse
/// failures and help/version carry no secondary failures or
/// captured diagnostics and resolve text (display text renders
/// verbatim under every mode); only dispatch into a selected leaf
/// can produce secondaries, handler diagnostics captured in
/// machine mode (06.13), or a resolved machine mode.
fn execute_full(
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
    // Secondary failures (#209).
    match result {
        Err(error) => (Err(error), Vec::new(), OutputMode::Text, Vec::new()),
        Ok(ParseOutcome::Help(text) | ParseOutcome::Version(text)) => (
            Ok(SyncOutcome::Display(text)),
            Vec::new(),
            OutputMode::Text,
            Vec::new(),
        ),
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
async fn execute_full_async<'a>(
    result: Result<ParseOutcome, CommandError>,
    selected: impl FnOnce(Invocation) -> Pin<Box<dyn Future<Output = ExecOutcome> + 'a>>,
) -> ExecOutcome {
    match result {
        Err(error) => (Err(error), Vec::new(), OutputMode::Text, Vec::new()),
        Ok(ParseOutcome::Help(text) | ParseOutcome::Version(text)) => (
            Ok(SyncOutcome::Display(text)),
            Vec::new(),
            OutputMode::Text,
            Vec::new(),
        ),
        Ok(ParseOutcome::Invoke(input)) => selected(input).await,
    }
}

/// Split a parse result into the outcome to return directly (parse
/// failure or display text, neither of which may start a runtime or
/// dispatch) or the invocation to execute.
#[cfg(feature = "tokio")]
fn unwrap_invoke(result: Result<ParseOutcome, CommandError>) -> Result<Invocation, ExecOutcome> {
    match result {
        Err(error) => Err((Err(error), Vec::new(), OutputMode::Text, Vec::new())),
        Ok(ParseOutcome::Help(text) | ParseOutcome::Version(text)) => Err((
            Ok(SyncOutcome::Display(text)),
            Vec::new(),
            OutputMode::Text,
            Vec::new(),
        )),
        Ok(ParseOutcome::Invoke(input)) => Ok(input),
    }
}

// Parameters mirror the synchronous tree executor; the hooks set is the
// only addition this path needs.

#[cfg(test)]
mod tests;
