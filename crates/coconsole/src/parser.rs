//! Translates validated declarations into Clap and normalizes invocation input.

use std::{collections::BTreeMap, ffi::OsString};

use crate::core_contracts::{
    error::CommandError,
    metadata::{CommandName, FlagMode, InputKind, JSON_FLAG_INPUT, PublicInput},
};
use clap::{Arg, ArgAction, ArgMatches, Command, error::ErrorKind, parser::ValueSource};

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
    /// Builds a standalone root parser, without adding a subcommand prefix.
    pub fn root<D>(app: &RootApplication<D>) -> Result<Self, CommandError> {
        let inputs = root_descriptor(app).metadata().inputs();
        Self::build(Scope::new(app.name(), &[], &[], inputs, None)?)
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

/// Normalized CLI tokens for the generated binders, excluding defaults.
#[doc(hidden)]
#[derive(Debug, Default)]
pub struct Invocation {
    path: Vec<String>,
    positionals: Vec<String>,
    /// Explicit options by canonical name: `None` is a switch supplied
    /// without a value; `Some(values)` holds every supplied value in
    /// invocation order (exactly one for a single-value flag).
    options: BTreeMap<&'static str, Option<Vec<String>>>,
    /// Whether the framework-reserved `--json` flag was present at any
    /// scope level (#20). Only ever set with the facade `json` feature;
    /// the flag is never inserted into `options`, so repeating it is
    /// idempotent and no bindable-option once-only check applies.
    json_present: bool,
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

    /// Whether the reserved `--json` global flag was supplied.
    pub fn json_present(&self) -> bool {
        self.json_present
    }

    /// Explicit option input by canonical name, regardless of argv spelling.
    pub fn option(&self, name: &str) -> Option<FlagInput<'_>> {
        self.options.get(name).map(|value| match value {
            None => FlagInput::Present,
            Some(values) if values.len() == 1 => FlagInput::Value(&values[0]),
            Some(values) => FlagInput::Values(values),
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
            if let InputKind::Flag {
                mode,
                repeatable,
                short,
                aliases,
                ..
            } = input.kind()
            {
                if repeatable && mode == FlagMode::Switch {
                    return Err(CommandError::general(format!(
                        "switch '--{}' cannot be repeatable",
                        input.name().as_str()
                    )));
                }
                let longs = core::iter::once(input.name()).chain(aliases.iter().copied());
                for spelling in longs {
                    let spelling = spelling.as_str();
                    check_long(spelling)?;
                    // The reserved `--json` spelling exists only with
                    // the json feature (#20); with it off, an application
                    // may declare its own `--json` flag.
                    let reserved_json =
                        cfg!(feature = "json") && spelling == JSON_FLAG_INPUT.name().as_str();
                    if spelling == "help" || (root && spelling == "version") || reserved_json {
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
        // Framework-reserved `--json` (SPEC-16): projected on every
        // scope like a global, but never declared as an application
        // input and never bound to a handler. Exists only with the
        // json feature; `Count` makes same-level repeats idempotent.
        // The argument id keeps the `--` prefix, like the built-in
        // `--help`/`--version` args, so a positional input named
        // `json` never collides with it.
        #[cfg(feature = "json")]
        {
            command = command.arg(
                Arg::new("--json")
                    .long(JSON_FLAG_INPUT.name().as_str())
                    .action(ArgAction::Count)
                    .help("Emit machine-readable (JSON) output"),
            );
        }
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
        // Presence at any scope level selects the global layer; it is
        // recorded as plain data and never enters the options map.
        #[cfg(feature = "json")]
        if matches.value_source("--json") == Some(ValueSource::CommandLine) {
            invocation.json_present = true;
        }
        for (index, input) in self.inputs.iter().enumerate() {
            let name = input.name().as_str();
            if matches.value_source(name) != Some(ValueSource::CommandLine) {
                continue;
            }
            let repeatable = matches!(
                input.kind(),
                InputKind::Flag {
                    mode: FlagMode::Value,
                    repeatable: true,
                    ..
                }
            );
            if index < self.globals && !repeatable && invocation.options.contains_key(name) {
                return Err(CommandError::invalid_usage(format!(
                    "global option '--{name}' may only be used once"
                )));
            }
            match input.kind() {
                InputKind::Flag { mode, .. } => {
                    let value = match mode {
                        FlagMode::Switch => None,
                        FlagMode::Value if repeatable => Some(
                            matches
                                .get_many::<String>(name)
                                .map(|values| values.cloned().collect())
                                .unwrap_or_default(),
                        ),
                        FlagMode::Value => matches
                            .get_one::<String>(name)
                            .map(|value| vec![value.clone()]),
                    };
                    match value {
                        // A repeatable flag projected at several levels
                        // collects the occurrences of every level in order.
                        Some(values) if repeatable => {
                            let entry = invocation.options.entry(name).or_insert(Some(Vec::new()));
                            match entry {
                                Some(existing) => existing.extend(values),
                                None => *entry = Some(values),
                            }
                        }
                        value => {
                            invocation.options.insert(name, value);
                        }
                    }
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

fn repeatable_from(input: &PublicInput<'_>) -> bool {
    matches!(
        input.kind(),
        InputKind::Flag {
            mode: FlagMode::Value,
            repeatable: true,
            ..
        }
    )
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
            repeatable,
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
                    let arg = arg.value_name(name).action(if repeatable {
                        ArgAction::Append
                    } else {
                        ArgAction::Set
                    });
                    match input.flag_rules().and_then(|rules| rules.default_value()) {
                        Some(default) => arg.default_value(default),
                        None if global => {
                            arg.help(if repeatable {
                                "Required when invoking a command; may appear at any level and may be repeated"
                            } else {
                                "Required when invoking a command; may appear at any level"
                            })
                        }
                        None if required => arg.required(true),
                        None => arg,
                    }
                }
            }
        }
        InputKind::Group { .. } => unreachable!("scope inputs are flattened"),
    };
    // Clap's Append rendering does not show that occurrences repeat, so a
    // repeatable flag without any synthesized note carries one (declared
    // help below still replaces it, as with the global-option note).
    if repeatable_from(input) && arg.get_help().is_none() {
        arg = arg.help("May be repeated; values are collected in invocation order");
    }
    // Declared help text replaces any synthesized note for this input.
    if let Some(help) = input.help() {
        arg = arg.help(help);
    }
    arg
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core_contracts::metadata::{
        CommandName, FlagMode, FlagRules, InputKind, PublicInput, Validation,
    };

    const fn flag(name: &'static str, required: bool) -> PublicInput<'static> {
        PublicInput::new(
            CommandName::new(name),
            InputKind::Flag {
                mode: FlagMode::Value,
                repeatable: false,
                short: None,
                aliases: &[],
                required,
            },
            Validation::None,
        )
    }

    #[test]
    fn scope_with_help_child_is_reserved() {
        let child = Scope::new("help", &[], &[], &[], None).expect("child scope");
        let scope = Scope::new("app", &[], &[], &[], Some(vec![child])).expect("root scope");

        let err = scope.validate(true).expect_err("help child reserved");
        assert!(
            err.message().contains("reserved subcommand 'help'"),
            "{}",
            err.message()
        );
    }

    #[test]
    fn scope_with_help_alias_child_is_reserved() {
        const HELP_ALIAS: &[CommandName<'static>] = &[CommandName::new("help")];
        let child = Scope::new("build", HELP_ALIAS, &[], &[], None).expect("child scope");
        let scope = Scope::new("app", &[], &[], &[], Some(vec![child])).expect("root scope");

        let err = scope.validate(true).expect_err("help alias child reserved");
        assert!(
            err.message().contains("reserved subcommand 'help'"),
            "{}",
            err.message()
        );
    }

    #[test]
    fn collect_allows_local_option_already_present_as_global() {
        const GLOBALS: &[PublicInput<'static>] = &[flag("glob", false)];
        const LOCALS: &[PublicInput<'static>] = &[flag("local", false)];
        let scope = Scope::new("app", &[], GLOBALS, LOCALS, None).expect("scope");
        let matches = scope
            .clap()
            .try_get_matches_from(["app", "--local", "x"])
            .expect("matches");
        let mut invocation = Invocation {
            path: Vec::new(),
            positionals: Vec::new(),
            options: std::collections::BTreeMap::from([("local", Some(vec!["pre".to_string()]))]),
            json_present: false,
        };

        scope
            .collect(&matches, &mut invocation)
            .expect("collect ok");
        assert!(matches!(
            invocation.option("local"),
            Some(FlagInput::Value("x"))
        ));
    }

    #[test]
    fn scope_clap_marks_only_the_leading_globals() {
        const GLOBALS: &[PublicInput<'static>] = &[flag("glob", true)];
        const LOCALS: &[PublicInput<'static>] = &[flag("local", true)];
        let scope = Scope::new("app", &[], GLOBALS, LOCALS, None).expect("scope");
        let command = scope.clap();

        let glob = command
            .get_arguments()
            .find(|arg| arg.get_id() == "glob")
            .expect("global arg");
        let glob_help = glob
            .get_help()
            .map(|help| help.to_string())
            .unwrap_or_default();
        assert!(
            glob_help.contains("Required when invoking a command"),
            "{glob_help}"
        );
        assert!(!glob.is_required_set());

        let local = command
            .get_arguments()
            .find(|arg| arg.get_id() == "local")
            .expect("local arg");
        assert!(local.is_required_set());
        let local_help = local
            .get_help()
            .map(|help| help.to_string())
            .unwrap_or_default();
        assert!(
            !local_help.contains("Required when invoking a command"),
            "{local_help}"
        );
    }

    #[cfg(feature = "json")]
    #[test]
    fn scope_reserves_the_json_spelling_by_name_and_alias_when_the_feature_is_on() {
        const JSON_NAME: &[CommandName<'static>] = &[CommandName::new("json")];
        const ALIASED: PublicInput<'static> = PublicInput::new(
            CommandName::new("output"),
            InputKind::Flag {
                mode: FlagMode::Switch,
                repeatable: false,
                short: None,
                aliases: JSON_NAME,
                required: false,
            },
            Validation::None,
        );
        const BY_NAME: &[PublicInput<'static>] = &[flag("json", false)];
        const BY_ALIAS: &[PublicInput<'static>] = &[ALIASED];
        for inputs in [BY_NAME, BY_ALIAS] {
            let scope = Scope::new("app", &[], &[], inputs, None).expect("scope");
            let err = scope.validate(true).expect_err("json spelling is reserved");
            assert!(
                err.message().contains("reserved option '--json'"),
                "{}",
                err.message()
            );
            assert_eq!(err.exit_code(), 1);
        }
    }

    #[cfg(feature = "json")]
    #[test]
    fn collect_records_the_reserved_flag_as_presence_without_binding_it() {
        let scope = Scope::new("app", &[], &[], &[], None).expect("scope");
        let matches = scope
            .clap()
            .try_get_matches_from(["app", "--json", "--json"])
            .expect("repeated reserved flag parses");
        let mut invocation = Invocation::default();
        scope
            .collect(&matches, &mut invocation)
            .expect("collect ok");
        assert!(invocation.json_present());
        assert!(invocation.option("json").is_none());
    }

    #[test]
    fn check_long_rejects_equals_and_needs_value_tracks_defaults() {
        assert!(check_long("verbose").is_ok());
        assert!(check_long("a=b").is_err());

        assert!(needs_value(&flag("count", true)));

        let with_default = flag("count", true).with_flag_rules(FlagRules::new(Some("4"), &[], &[]));
        assert!(!needs_value(&with_default));

        assert!(!needs_value(&flag("count", false)));

        let switch = PublicInput::new(
            CommandName::new("loud"),
            InputKind::Flag {
                mode: FlagMode::Switch,
                repeatable: false,
                short: None,
                aliases: &[],
                required: true,
            },
            Validation::None,
        );
        assert!(!needs_value(&switch));
    }
}
