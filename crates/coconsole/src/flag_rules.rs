//! Apply canonical metadata to normalized option input, without a CLI grammar.

use coconsole_core::{
    error::CommandError,
    metadata::{FlagMode, InputKind, PublicInput},
};

use crate::__internal::{FlagInput, parse_required};

/// Bind one value-bearing option, falling back only when it was not supplied.
pub fn bind_value_flag<T: core::str::FromStr>(
    option: &PublicInput<'_>,
    raw: Option<FlagInput<'_>>,
) -> Result<T, CommandError> {
    let name = option.name().as_str();
    if !matches!(
        option.kind(),
        InputKind::Flag {
            mode: FlagMode::Value,
            ..
        }
    ) {
        return Err(CommandError::general(format!(
            "'--{name}' is not a value-bearing option"
        )));
    }

    match raw {
        Some(FlagInput::Value(value)) => parse_required(name, Some(value), "option", "--"),
        Some(FlagInput::Present) => parse_required(name, None, "option", "--"),
        None => match option.flag_rules().and_then(|rules| rules.default_value()) {
            Some(default) => default.parse().map_err(|_| {
                CommandError::general(format!("invalid default for option '--{name}'"))
            }),
            None => parse_required(name, None, "option", "--"),
        },
    }
}

/// Validate named-option rules before binding or invoking the handler.
///
/// The callback reports explicit occurrences by canonical long name; a short
/// spelling has already been normalized by the caller. Do not insert defaults
/// into that source, since defaults neither activate nor satisfy relations.
pub fn validate_flag_rules(
    inputs: &[PublicInput<'_>],
    supplied: impl Fn(&str) -> bool,
) -> Result<(), CommandError> {
    validate_scope(inputs, inputs, &supplied)
}

fn validate_scope(
    inputs: &[PublicInput<'_>],
    scope: &[PublicInput<'_>],
    supplied: &impl Fn(&str) -> bool,
) -> Result<(), CommandError> {
    for input in inputs {
        let kind = input.kind();
        if let InputKind::Group { members } = kind {
            validate_scope(members, scope, supplied)?;
        }
        let Some(rules) = input.flag_rules() else {
            continue;
        };
        let name = input.name().as_str();
        let InputKind::Flag { mode, .. } = kind else {
            return Err(CommandError::general(format!(
                "input '{name}' is not a named option"
            )));
        };
        if mode == FlagMode::Switch && rules.default_value().is_some() {
            return Err(CommandError::general(format!(
                "switch '--{name}' cannot declare a default"
            )));
        }
        for other in rules.requires().iter().chain(rules.conflicts()) {
            let other = other.as_str();
            if other == name || !has_flag(scope, other) {
                return Err(CommandError::general(format!(
                    "option '--{name}' has an invalid constraint target '--{other}'"
                )));
            }
        }
        if !supplied(name) {
            continue;
        }
        for other in rules.requires() {
            let other = other.as_str();
            if !supplied(other) {
                return Err(CommandError::invalid_usage(format!(
                    "option '--{name}' requires '--{other}'"
                )));
            }
        }
        for other in rules.conflicts() {
            let other = other.as_str();
            if supplied(other) {
                return Err(CommandError::invalid_usage(format!(
                    "option '--{name}' conflicts with '--{other}'"
                )));
            }
        }
    }
    Ok(())
}

fn has_flag(inputs: &[PublicInput<'_>], name: &str) -> bool {
    inputs.iter().any(|input| match input.kind() {
        InputKind::Flag { .. } => input.name().as_str() == name,
        InputKind::Group { members } => has_flag(members, name),
        InputKind::Positional => false,
    })
}
