//! Translate validated declarations into Clap and normalize invocation input.

use std::{collections::BTreeMap, ffi::OsString};

use clap::{Arg, ArgAction, ArgMatches, Command, error::ErrorKind, parser::ValueSource};
use coconsole_core::{
    error::CommandError,
    metadata::{CommandName, FlagMode, InputKind, PublicInput},
};

use crate::{
    __internal::{FlagInput, root_descriptor},
    RootApplication,
    commands::{CommandSet, Entry, project_global_options},
    flag_rules::{validate_flag_definitions, validate_flag_presence},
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
    /// Build a standalone root parser, without adding a subcommand prefix.
    pub fn root<D>(app: &RootApplication<D>) -> Result<Self, CommandError> {
        let inputs = root_descriptor(app).metadata().inputs();
        Self::build(Scope::new(app.name(), &[], &[], inputs, None)?)
    }

    /// Build a nested parser from descriptors and declared global metadata.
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

    /// Supply application version metadata and enable the root version flag.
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

    /// Render the canonical scope's help without parsing or running a handler.
    pub fn help(&self, path: &[&str]) -> Option<String> {
        let mut command = self.command.clone();
        command.build();
        let mut current = &mut command;
        for segment in path {
            current = current.find_subcommand_mut(segment)?;
        }
        Some(current.render_long_help().to_string())
    }

    /// Parse argv including argv[0]; display requests return before binding.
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
    /// Rendered help. Do not execute the command.
    Help(String),
    /// The application version. Do not execute the command.
    Version(String),
    /// Explicit CLI input ready for binding.
    Invoke(Invocation),
}

/// Normalized CLI tokens for the generated binders, excluding defaults.
#[doc(hidden)]
#[derive(Debug, Default)]
pub struct Invocation {
    path: Vec<String>,
    positionals: Vec<String>,
    options: BTreeMap<&'static str, Option<String>>,
}

impl Invocation {
    /// Canonical subcommand segments; empty for a standalone root.
    pub fn path(&self) -> &[String] {
        &self.path
    }

    /// Explicit positional values in metadata order.
    pub fn positionals(&self) -> impl Iterator<Item = &str> {
        self.positionals.iter().map(String::as_str)
    }

    /// Explicit option input by canonical name, regardless of argv spelling.
    pub fn option(&self, name: &str) -> Option<FlagInput<'_>> {
        self.options.get(name).map(|value| match value {
            Some(value) => FlagInput::Value(value),
            None => FlagInput::Present,
        })
    }
}

impl Scope {
    fn new(
        name: &str,
        aliases: &'static [CommandName<'static>],
        globals: &'static [PublicInput<'static>],
        locals: &'static [PublicInput<'static>],
        children: Option<Vec<Self>>,
    ) -> Result<Self, CommandError> {
        let mut inputs = globals.to_vec();
        flatten(locals, &mut inputs)?;
        Ok(Self {
            name: name.to_owned(),
            aliases,
            inputs,
            globals: globals.len(),
            children,
        })
    }

    fn group(
        name: &str,
        aliases: &'static [CommandName<'static>],
        commands: &CommandSet,
        globals: &'static [PublicInput<'static>],
    ) -> Result<Self, CommandError> {
        let children = commands
            .entries
            .iter()
            .map(|entry| {
                let identity = entry.identity();
                let name = identity.effective_name().as_str();
                let aliases = identity.aliases();
                match entry {
                    Entry::Command(command) => {
                        let metadata = &command.metadata;
                        Self::new(name, aliases, globals, metadata.inputs(), None)
                    }
                    Entry::Group { children, .. } => Self::group(name, aliases, children, globals),
                }
            })
            .collect::<Result<_, _>>()?;
        Self::new(name, aliases, globals, &[], Some(children))
    }

    fn validate(&self, root: bool) -> Result<(), CommandError> {
        check_token(&self.name)?;
        for alias in self.aliases {
            check_token(alias.as_str())?;
        }
        for input in &self.inputs {
            check_token(input.name().as_str())?;
            if let InputKind::Flag { short, aliases, .. } = input.kind() {
                let longs = core::iter::once(input.name()).chain(aliases.iter().copied());
                for spelling in longs {
                    let spelling = spelling.as_str();
                    check_long(spelling)?;
                    if spelling == "help" || (root && spelling == "version") {
                        return Err(self.reserved("option", format_args!("--{spelling}")));
                    }
                }
                if let Some(short) = short {
                    let spelling = short.get();
                    if spelling == 'h' || (root && spelling == 'V') {
                        return Err(self.reserved("option", format_args!("-{spelling}")));
                    }
                }
            }
        }

        if let Some(children) = &self.children {
            for child in children {
                if child.name == "help"
                    || child.aliases.iter().any(|alias| alias.as_str() == "help")
                {
                    return Err(self.reserved("subcommand", "help"));
                }
                child.validate(false)?;
            }
        } else {
            validate_flag_definitions(&self.inputs)?;
        }
        Ok(())
    }

    fn reserved(&self, kind: &str, spelling: impl core::fmt::Display) -> CommandError {
        CommandError::general(format!(
            "reserved {kind} '{spelling}' in scope '{}'",
            self.name
        ))
    }

    fn clap(&self) -> Command {
        let mut command = Command::new(self.name.clone())
            .disable_help_flag(true)
            .disable_version_flag(true)
            .disable_help_subcommand(self.children.is_none())
            .arg(
                Arg::new("--help")
                    .long("help")
                    .short('h')
                    .action(ArgAction::Help)
                    .help("Print help"),
            )
            .visible_aliases(self.aliases.iter().map(|name| name.as_str()))
            .args(
                self.inputs
                    .iter()
                    .enumerate()
                    .map(|(index, input)| clap_arg(input, index < self.globals)),
            );
        if let Some(children) = &self.children {
            command = command
                .subcommand_required(true)
                .subcommands(children.iter().map(Self::clap));
        }
        command
    }

    fn collect(
        &self,
        matches: &ArgMatches,
        invocation: &mut Invocation,
    ) -> Result<(), CommandError> {
        for (index, input) in self.inputs.iter().enumerate() {
            let name = input.name().as_str();
            if matches.value_source(name) != Some(ValueSource::CommandLine) {
                continue;
            }
            if index < self.globals && invocation.options.contains_key(name) {
                return Err(CommandError::invalid_usage(format!(
                    "global option '--{name}' may only be used once"
                )));
            }
            match input.kind() {
                InputKind::Flag { mode, .. } => {
                    let value = match mode {
                        FlagMode::Switch => None,
                        FlagMode::Value => matches.get_one::<String>(name).cloned(),
                    };
                    invocation.options.insert(name, value);
                }
                InputKind::Positional => invocation
                    .positionals
                    .extend(matches.get_one::<String>(name).cloned()),
                InputKind::Group { .. } => unreachable!("scope inputs are flattened"),
            }
        }

        if let Some(children) = &self.children {
            let (name, matches) = matches.subcommand().ok_or_else(|| {
                CommandError::invalid_usage(format!("missing subcommand for '{}'", self.name))
            })?;
            let child = children
                .iter()
                .find(|child| child.name == name)
                .ok_or_else(|| {
                    CommandError::general(format!("parser selected unknown subcommand '{name}'"))
                })?;
            invocation.path.push(name.to_owned());
            child.collect(matches, invocation)?;
        } else {
            validate_flag_presence(&self.inputs, &mut |name| {
                invocation.options.contains_key(name)
            })?;
            for input in &self.inputs {
                let name = input.name().as_str();
                if needs_value(input) && !invocation.options.contains_key(name) {
                    return Err(CommandError::invalid_usage(format!(
                        "missing option '--{name}'"
                    )));
                }
            }
        }
        Ok(())
    }
}

fn flatten(
    inputs: &[PublicInput<'static>],
    scope: &mut Vec<PublicInput<'static>>,
) -> Result<(), CommandError> {
    for &input in inputs {
        match input.kind() {
            InputKind::Group { members } => {
                if input.flag_rules().is_some() {
                    return Err(CommandError::general(format!(
                        "input '{}' is not a named option",
                        input.name().as_str()
                    )));
                }
                flatten(members, scope)?;
            }
            _ => scope.push(input),
        }
    }
    Ok(())
}

fn check_token(name: &str) -> Result<(), CommandError> {
    if !CommandName::new(name).is_cli_token() {
        Err(CommandError::general(format!(
            "invalid CLI spelling {name:?}"
        )))
    } else {
        Ok(())
    }
}

fn check_long(name: &str) -> Result<(), CommandError> {
    check_token(name)?;
    if name.contains('=') {
        return Err(CommandError::general(format!(
            "invalid long option spelling '--{name}'"
        )));
    }
    Ok(())
}

fn needs_value(input: &PublicInput<'_>) -> bool {
    matches!(
        input.kind(),
        InputKind::Flag {
            mode: FlagMode::Value,
            required: true,
            ..
        }
    ) && input
        .flag_rules()
        .and_then(|rules| rules.default_value())
        .is_none()
}

fn clap_arg(input: &PublicInput<'static>, global: bool) -> Arg {
    let name = input.name().as_str();
    let arg = Arg::new(name);
    let mut arg = match input.kind() {
        InputKind::Positional => arg.value_name(name).required(true),
        InputKind::Flag {
            mode,
            short,
            aliases,
            required,
        } => {
            // Project each global on each node without Clap's global propagation:
            // that propagation discards the earlier explicit occurrence during a descent.
            let mut arg = arg
                .long(name)
                .visible_aliases(aliases.iter().map(|alias| alias.as_str()));
            if let Some(short) = short {
                arg = arg.short(short.get());
            }
            match mode {
                FlagMode::Switch => arg.action(ArgAction::SetTrue),
                FlagMode::Value => {
                    let arg = arg.value_name(name).action(ArgAction::Set);
                    match input.flag_rules().and_then(|rules| rules.default_value()) {
                        Some(default) => arg.default_value(default),
                        None if global => {
                            arg.help("Required when invoking a command; may appear at any level")
                        }
                        None if required => arg.required(true),
                        None => arg,
                    }
                }
            }
        }
        InputKind::Group { .. } => unreachable!("scope inputs are flattened"),
    };
    // Declared help text replaces any synthesized note for this input; inputs
    // without declared text keep today's rendering exactly.
    if let Some(help) = input.help() {
        arg = arg.help(help);
    }
    arg
}
