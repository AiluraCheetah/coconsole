//! Clap projection: declared inputs become clap arguments.

use clap::{Arg, ArgAction, Command};

#[cfg(feature = "json")]
use crate::core_contracts::metadata::JSON_FLAG_INPUT;
use crate::core_contracts::metadata::{FlagMode, InputKind, PublicInput};

use super::Scope;

impl Scope {
    pub(super) fn clap(&self) -> Command {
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
        // Framework-reserved `--json`: projected on every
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
