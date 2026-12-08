//! Minimal, synchronous execution through generated command descriptors.

use std::{any::Any, ffi::OsString};

use coconsole_container::{FrozenServices, ResolveError};
use coconsole_core::{error::CommandError, metadata::PublicInput};

use crate::{
    CommandSet, RootApplication,
    application::root_descriptor,
    parser::{Invocation, ParseOutcome, Parser},
};

/// Generated callback for a synchronous command.
///
/// The third argument is the application's frozen registry, present only when
/// the application supplied one; generated adapters resolve injected
/// parameters from it after CLI binding and before the handler runs.
#[doc(hidden)]
pub type SyncAdapter = fn(
    &Invocation,
    Option<Box<dyn Any>>,
    Option<&FrozenServices>,
) -> Result<Box<dyn Any>, CommandError>;

/// Failure for a required injected parameter when no registry was supplied.
#[doc(hidden)]
pub fn missing_service_registry(service: &'static str) -> CommandError {
    CommandError::general(format!(
        "command requires service '{service}' but the application supplied no frozen service registry"
    ))
}

/// Map a service resolution failure to a general command failure.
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
    bind: fn(&Invocation) -> Result<Box<dyn Any>, CommandError>,
}

/// Pair the generated flag metadata and its typed binder.
#[doc(hidden)]
pub const fn generated_globals(
    inputs: &'static [PublicInput<'static>],
    bind: fn(&Invocation) -> Result<Box<dyn Any>, CommandError>,
) -> GlobalFlags {
    GlobalFlags { inputs, bind }
}

/// Move the opted-in global group into the selected handler.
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

/// Parse and execute a declaratively composed root without an async runtime.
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
    execute(parse(Parser::root(root)?, version, args)?, |input| {
        invoke(
            root_descriptor(root).sync_adapter(),
            input,
            None,
            root.services(),
        )
    })
}

/// Parse and execute a leaf in the explicitly registered command hierarchy.
#[doc(hidden)]
pub fn execute_nested<I, T>(
    name: &str,
    commands: &CommandSet,
    globals: &'static [PublicInput<'static>],
    services: Option<&FrozenServices>,
    version: Option<&str>,
    args: I,
) -> Result<SyncOutcome, CommandError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    execute_command_tree(name, commands, globals, None, services, version, args)
}

pub(crate) fn execute_application<I, T>(
    name: &str,
    commands: &CommandSet,
    globals: Option<&GlobalFlags>,
    services: Option<&FrozenServices>,
    version: Option<&str>,
    args: I,
) -> Result<SyncOutcome, CommandError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let inputs = globals.map_or(&[][..], |group| group.inputs);
    execute_command_tree(name, commands, inputs, globals, services, version, args)
}

fn execute_command_tree<I, T>(
    name: &str,
    commands: &CommandSet,
    inputs: &'static [PublicInput<'static>],
    globals: Option<&GlobalFlags>,
    services: Option<&FrozenServices>,
    version: Option<&str>,
    args: I,
) -> Result<SyncOutcome, CommandError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    execute(
        parse(Parser::nested(name, commands, inputs)?, version, args)?,
        |input| {
            let command = commands
                .leaf(input.path(), |_| {})
                .ok_or_else(|| CommandError::general("missing selected command descriptor"))?;
            invoke(command.adapter, input, globals, services)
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

fn execute(
    result: ParseOutcome,
    selected: impl FnOnce(&Invocation) -> Result<SyncOutcome, CommandError>,
) -> Result<SyncOutcome, CommandError> {
    match result {
        ParseOutcome::Help(text) | ParseOutcome::Version(text) => Ok(SyncOutcome::Display(text)),
        ParseOutcome::Invoke(input) => selected(&input),
    }
}

fn invoke(
    adapter: Option<SyncAdapter>,
    input: &Invocation,
    globals: Option<&GlobalFlags>,
    services: Option<&FrozenServices>,
) -> Result<SyncOutcome, CommandError> {
    let adapter = adapter.ok_or_else(|| {
        CommandError::general("command requires an execution path beyond the minimal sync executor")
    })?;
    let bound = globals.map(|group| (group.bind)(input)).transpose()?;
    adapter(input, bound, services).map(SyncOutcome::Returned)
}
