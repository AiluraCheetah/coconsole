//! Tree execution: parsing plus sync/async/tokio leaf dispatch over a
//! validated command set.

use std::ffi::OsString;
use std::future::Future;
use std::pin::Pin;

use crate::console::{DiagnosticCapture, DiagnosticCaptureFuture};
use crate::core_contracts::command::ExecutionMode;
use crate::core_contracts::metadata::PublicInput;
use crate::dispatch::{AsyncDispatch, SyncDispatch, invoke, invoke_async};
use crate::output::OutputMode;
use crate::parser::{Invocation, Parser};
use coconsole_container::FrozenServices;

use crate::{CommandSet, HookSet};

#[cfg(feature = "tokio")]
use super::abi::TokioFlavor;
use super::abi::{generated_invocation_context, resolve_output_mode};
#[cfg(feature = "tokio")]
use super::fold::unwrap_invoke;
use super::fold::{ExecOutcome, execute_full, execute_full_async, missing_descriptor, parse};
use super::globals::GlobalFlags;
#[cfg(feature = "tokio")]
use super::root::block_on_tokio;
#[cfg(feature = "tokio")]
use crate::parser::ParseOutcome;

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
                // Handler diagnostic capture: entered for the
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
                tree_async_future(
                    self.name,
                    self.commands,
                    input,
                    self.globals,
                    self.services,
                    self.hooks,
                    self.per_call_mode,
                )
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
                let machine_disabled = self
                    .commands
                    .leaf(input.path(), |_| {})
                    .map_or(false, |command| command.metadata.machine_disabled());
                let output_mode = resolve_output_mode(self.per_call_mode, &input, machine_disabled);
                match block_on_tokio(flavor, || {
                    execute_full_async(Ok(ParseOutcome::Invoke(input)), |input| {
                        tree_async_future(
                            self.name,
                            self.commands,
                            input,
                            self.globals,
                            self.services,
                            self.hooks,
                            self.per_call_mode,
                        )
                    })
                }) {
                    Ok(outcome) => outcome,
                    Err(error) => (Err(error), Vec::new(), output_mode, Vec::new()),
                }
            }
        }
    }
}

/// One async tree invocation for the caller-polled and tokio paths.
fn tree_async_future<'a>(
    name: &'a str,
    commands: &'a CommandSet,
    input: Invocation,
    globals: Option<&'a GlobalFlags>,
    services: Option<&'a FrozenServices>,
    hooks: Option<&'a HookSet>,
    per_call_mode: Option<OutputMode>,
) -> Pin<Box<dyn Future<Output = ExecOutcome> + 'a>> {
    Box::pin(async move {
        invoke_tree_async(
            name,
            commands,
            &input,
            globals,
            services,
            hooks,
            per_call_mode,
        )
        .await
    })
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
    // Handler diagnostic capture: entered per poll segment by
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
