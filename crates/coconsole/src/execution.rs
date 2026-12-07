//! Minimal, synchronous execution through generated command descriptors.

use std::{any::Any, ffi::OsString};

use coconsole_core::{error::CommandError, metadata::PublicInput};

use crate::{
    CommandSet, RootApplication,
    application::root_descriptor,
    parser::{Invocation, ParseOutcome, Parser},
};

/// Generated callback for a synchronous command without injected services.
#[doc(hidden)]
pub type SyncAdapter = fn(&Invocation) -> Result<Box<dyn Any>, CommandError>;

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
        invoke(root_descriptor(root).sync_adapter(), input)
    })
}

/// Parse and execute a leaf in the explicitly registered command hierarchy.
#[doc(hidden)]
pub fn execute_nested<I, T>(
    name: &str,
    commands: &CommandSet,
    globals: &'static [PublicInput<'static>],
    version: Option<&str>,
    args: I,
) -> Result<SyncOutcome, CommandError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    execute(
        parse(Parser::nested(name, commands, globals)?, version, args)?,
        |input| {
            let command = commands
                .leaf(input.path(), |_| {})
                .ok_or_else(|| CommandError::general("missing selected command descriptor"))?;
            invoke(command.adapter, input)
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

fn invoke(adapter: Option<SyncAdapter>, input: &Invocation) -> Result<SyncOutcome, CommandError> {
    let adapter = adapter.ok_or_else(|| {
        CommandError::general("command requires an execution path beyond the minimal sync executor")
    })?;
    adapter(input).map(SyncOutcome::Returned)
}
