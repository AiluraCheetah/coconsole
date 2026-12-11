//! Applies canonical metadata to normalized option input, without a CLI grammar.

use crate::core_contracts::{
    error::CommandError,
    metadata::{FlagMode, InputKind, PublicInput},
};

use crate::__internal::{FlagInput, parse_required};

/// A value-bearing option whose authored default has already been decoded.
pub struct PreparedValueFlag<'a, T> {
    name: &'a str,
    default: Option<T>,
}

impl<T: core::str::FromStr> PreparedValueFlag<'_, T> {
    /// Binds explicit input, using the decoded default only when absent.
    pub fn bind(self, raw: Option<FlagInput<'_>>) -> Result<T, CommandError> {
        match raw {
            Some(FlagInput::Value(value)) => parse_required(self.name, Some(value), "option", "--"),
            Some(FlagInput::Values(_)) => Err(CommandError::invalid_usage(format!(
                "option '--{}' cannot be used multiple times",
                self.name
            ))),
            Some(FlagInput::Present) => parse_required(self.name, None, "option", "--"),
            None => self
                .default
                .map_or_else(|| parse_required(self.name, None, "option", "--"), Ok),
        }
    }
}

/// Checks the authored default against the actual binding type before reading input.
pub fn prepare_value_flag<'a, T: core::str::FromStr>(
    option: &PublicInput<'a>,
) -> Result<PreparedValueFlag<'a, T>, CommandError> {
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
    let default = option
        .flag_rules()
        .and_then(|rules| rules.default_value())
        .map(|raw| {
            raw.parse().map_err(|_| {
                CommandError::general(format!("invalid default for option '--{name}'"))
            })
        })
        .transpose()?;
    Ok(PreparedValueFlag { name, default })
}

/// Prepares and binds a single value-bearing option.
pub fn bind_value_flag<T: core::str::FromStr>(
    option: &PublicInput<'_>,
    raw: Option<FlagInput<'_>>,
) -> Result<T, CommandError> {
    prepare_value_flag(option)?.bind(raw)
}

/// Validates named-option rules before binding or invoking the handler.
///
/// The callback reports explicit occurrences by canonical long name; a short
/// spelling has already been normalized by the caller. Defaults must not be
/// inserted into that source. Malformed rules are rejected before consulting it.
pub fn validate_flag_rules(
    inputs: &[PublicInput<'_>],
    mut supplied: impl FnMut(&str) -> bool,
) -> Result<(), CommandError> {
    validate_flag_definitions(inputs)?;
    validate_flag_presence(inputs, &mut supplied)
}

pub(crate) fn validate_flag_presence(
    inputs: &[PublicInput<'_>],
    supplied: &mut impl FnMut(&str) -> bool,
) -> Result<(), CommandError> {
    visit_inputs(inputs, &mut |input| {
        validate_presence(input, &mut *supplied)
    })
}

pub(crate) fn validate_flag_definitions(inputs: &[PublicInput<'_>]) -> Result<(), CommandError> {
    visit_inputs(inputs, &mut |input| validate_definition(input, inputs))
}

fn visit_inputs<'a>(
    inputs: &[PublicInput<'a>],
    visit: &mut impl FnMut(PublicInput<'a>) -> Result<(), CommandError>,
) -> Result<(), CommandError> {
    for &input in inputs {
        visit(input)?;
        if let InputKind::Group { members } = input.kind() {
            visit_inputs(members, visit)?;
        }
    }
    Ok(())
}

fn validate_definition(
    input: PublicInput<'_>,
    scope: &[PublicInput<'_>],
) -> Result<(), CommandError> {
    let Some(rules) = input.flag_rules() else {
        return Ok(());
    };
    let name = input.name();
    let display = name.as_str();
    let InputKind::Flag { mode, .. } = input.kind() else {
        return Err(CommandError::general(format!(
            "input '{display}' is not a named option"
        )));
    };
    if mode == FlagMode::Switch && rules.default_value().is_some() {
        return Err(CommandError::general(format!(
            "switch '--{display}' cannot declare a default"
        )));
    }
    for other in rules.requires().iter().chain(rules.conflicts()) {
        if *other == name || find_flag(scope, other.as_str()).is_none() {
            let other = other.as_str();
            return Err(CommandError::general(format!(
                "option '--{display}' has an invalid constraint target '--{other}'"
            )));
        }
    }
    for required in rules.requires() {
        let required_name = required.as_str();
        let reverse_conflict = find_flag(scope, required_name)
            .and_then(|flag| flag.flag_rules())
            .is_some_and(|reverse| reverse.conflicts().contains(&name));
        if rules.conflicts().contains(required) || reverse_conflict {
            return Err(CommandError::general(format!(
                "option '--{display}' requires '--{required_name}' but the two options conflict"
            )));
        }
    }
    Ok(())
}

fn validate_presence(
    input: PublicInput<'_>,
    supplied: &mut impl FnMut(&str) -> bool,
) -> Result<(), CommandError> {
    let Some(rules) = input.flag_rules() else {
        return Ok(());
    };
    let name = input.name().as_str();
    if !supplied(name) {
        return Ok(());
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
    Ok(())
}

fn find_flag<'a>(inputs: &[PublicInput<'a>], name: &str) -> Option<PublicInput<'a>> {
    inputs.iter().find_map(|input| match input.kind() {
        InputKind::Flag { .. } if input.name().as_str() == name => Some(*input),
        InputKind::Group { members } => find_flag(members, name),
        _ => None,
    })
}
