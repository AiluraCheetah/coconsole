//! Translates validated declarations into Clap and normalizes invocation input.

use std::ffi::OsString;

use crate::core_contracts::{
    error::CommandError,
    metadata::{CommandName, PublicInput},
};
use clap::{Arg, ArgAction, Command, error::ErrorKind};

use crate::{
    __internal::root_descriptor,
    RootApplication,
    commands::{CommandSet, project_global_options},
};

/// Internal parser built from a declared root or a frozen command tree.
#[doc(hidden)]
pub struct Parser {
    scope: Scope,
    command: Command,
}

#[derive(Debug)]
struct Scope {
    name: String,
    aliases: &'static [CommandName<'static>],
    inputs: Vec<PublicInput<'static>>,
    globals: usize,
    children: Option<Vec<Self>>,
}

impl Parser {
    /// Builds a standalone root parser, without adding a subcommand prefix.
    pub fn root<D>(app: &RootApplication<D>) -> Result<Self, CommandError> {
        Self::root_with_inputs(app.name(), root_descriptor(app).metadata().inputs())
    }

    /// Builds a standalone root parser from the concrete name and inputs
    /// it needs, without reference to the owning application type. The
    /// execution paths construct roots this way; [`Parser::root`] remains
    /// the `__internal` compatibility entry point.
    pub(crate) fn root_with_inputs(
        name: &str,
        inputs: &'static [PublicInput<'static>],
    ) -> Result<Self, CommandError> {
        Self::build(Scope::new(name, &[], &[], inputs, None)?)
    }

    /// Builds a nested parser from descriptors and declared global metadata.
    pub fn nested(
        name: &str,
        commands: &CommandSet,
        globals: &'static [PublicInput<'static>],
    ) -> Result<Self, CommandError> {
        project_global_options(commands, globals)
            .map_err(|error| CommandError::general(error.to_string()))?;
        Self::build(Scope::group(name, &[], commands, globals)?)
    }

    fn build(scope: Scope) -> Result<Self, CommandError> {
        scope.validate(true)?;
        let command = scope.clap();
        Ok(Self { scope, command })
    }

    /// Supplies application version metadata and enables the root version flag.
    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        if self.command.get_version().is_none() {
            self.command = self.command.arg(
                Arg::new("--version")
                    .long("version")
                    .short('V')
                    .action(ArgAction::Version)
                    .help("Print version"),
            );
        }
        self.command = self.command.version(version.into());
        self
    }

    /// Renders the canonical scope's help without parsing or running a handler.
    pub fn help(&self, path: &[&str]) -> Option<String> {
        let mut command = self.command.clone();
        command.build();
        let mut current = &mut command;
        for segment in path {
            current = current.find_subcommand_mut(segment)?;
        }
        Some(current.render_long_help().to_string())
    }

    /// Parses argv including argv[0]; display requests return before binding.
    pub fn parse<I, T>(&self, args: I) -> Result<ParseOutcome, CommandError>
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        let matches = match self.command.clone().try_get_matches_from(args) {
            Ok(matches) => matches,
            Err(output) => {
                let text = output.to_string();
                return match output.kind() {
                    ErrorKind::DisplayHelp => Ok(ParseOutcome::Help(text)),
                    ErrorKind::DisplayVersion => Ok(ParseOutcome::Version(text)),
                    _ => Err(CommandError::invalid_usage(text)),
                };
            }
        };
        let mut invocation = Invocation::default();
        self.scope.collect(&matches, &mut invocation)?;
        Ok(ParseOutcome::Invoke(invocation))
    }
}

/// A display fast path or normalized input eligible for binding.
#[doc(hidden)]
#[derive(Debug)]
pub enum ParseOutcome {
    /// Rendered help; the command does not execute.
    Help(String),
    /// The application version; the command does not execute.
    Version(String),
    /// Explicit CLI input ready for binding.
    Invoke(Invocation),
}

mod clap_adapter;
mod collect;
mod scope;

pub use collect::Invocation;

#[cfg(test)]
mod tests;
