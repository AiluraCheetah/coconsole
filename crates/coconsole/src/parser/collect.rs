//! Match collection: clap matches folded into one [`Invocation`].

use std::collections::BTreeMap;

use clap::{ArgMatches, parser::ValueSource};

use crate::__internal::FlagInput;
use crate::core_contracts::error::CommandError;
use crate::core_contracts::metadata::{FlagMode, InputKind, PublicInput};
use crate::input::flag_rules::validate_flag_presence;

use super::Scope;

/// Normalized CLI tokens for the generated binders, excluding defaults.
#[doc(hidden)]
#[derive(Debug, Default)]
pub struct Invocation {
    pub(super) path: Vec<String>,
    pub(super) positionals: Vec<String>,
    /// Explicit options by canonical name: `None` is a switch supplied
    /// without a value; `Some(values)` holds every supplied value in
    /// invocation order (exactly one for a single-value flag).
    pub(super) options: BTreeMap<&'static str, Option<Vec<String>>>,
    /// Whether the framework-reserved `--json` flag was present at any
    /// scope level. Only ever set with the facade `json` feature;
    /// the flag is never inserted into `options`, so repeating it is
    /// idempotent and no bindable-option once-only check applies.
    pub(super) json_present: bool,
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
    pub(super) fn collect(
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

pub(super) fn needs_value(input: &PublicInput<'_>) -> bool {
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
