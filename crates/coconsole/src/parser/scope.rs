//! Scope construction and validation: declared inputs flattened and
//! checked before any clap command is built.

use crate::commands::{CommandSet, Entry};
use crate::core_contracts::error::CommandError;
use crate::core_contracts::metadata::{
    CommandName, FlagMode, InputKind, JSON_FLAG_INPUT, PublicInput,
};
use crate::input::flag_rules::validate_flag_definitions;

use super::Scope;

impl Scope {
    pub(super) fn new(
        name: &str,
        aliases: &[CommandName<'static>],
        globals: &'static [PublicInput<'static>],
        locals: &'static [PublicInput<'static>],
        children: Option<Vec<Self>>,
    ) -> Result<Self, CommandError> {
        let mut inputs = globals.to_vec();
        flatten(locals, &mut inputs)?;
        Ok(Self {
            name: name.to_owned(),
            aliases: aliases.to_vec(),
            inputs,
            globals: globals.len(),
            children,
        })
    }

    pub(super) fn group(
        name: &str,
        aliases: &[CommandName<'static>],
        commands: &CommandSet,
        globals: &'static [PublicInput<'static>],
    ) -> Result<Self, CommandError> {
        let children = commands
            .entries
            .iter()
            .map(|entry| {
                let identity = entry.identity();
                let name = identity.effective_name().as_str();
                let aliases = entry.aliases();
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

    pub(super) fn validate(&self, root: bool) -> Result<(), CommandError> {
        check_token(&self.name)?;
        for alias in &self.aliases {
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
                    // the json feature; with it off, an application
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
}

pub(super) fn flatten(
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

pub(super) fn check_token(name: &str) -> Result<(), CommandError> {
    if !CommandName::new(name).is_cli_token() {
        Err(CommandError::general(format!(
            "invalid CLI spelling {name:?}"
        )))
    } else {
        Ok(())
    }
}

pub(super) fn check_long(name: &str) -> Result<(), CommandError> {
    check_token(name)?;
    if name.contains('=') {
        return Err(CommandError::general(format!(
            "invalid long option spelling '--{name}'"
        )));
    }
    Ok(())
}
