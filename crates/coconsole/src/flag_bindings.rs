//! Flag/positional binders emitted by derive expansions: the generated
//! code ABI for turning parser sources into typed handler arguments.

use crate::core_contracts::error::CommandError;
use crate::core_contracts::metadata::PublicInput;

type GroupBinder<T> = for<'a> fn(
    &mut dyn Iterator<Item = &'a str>,
    &mut dyn FnMut(&str) -> Option<FlagInput<'a>>,
) -> Result<T, CommandError>;

/// Opaque group metadata and binder emitted together by `#[derive(Args)]`.
pub struct ArgumentGroup<T> {
    inputs: &'static [PublicInput<'static>],
    bind: GroupBinder<T>,
}

impl<T> ArgumentGroup<T> {
    /// Canonical leaf metadata in declaration order.
    pub const fn inputs(&self) -> &'static [PublicInput<'static>] {
        self.inputs
    }

    /// Binds fields using the enclosing command's parser sources.
    pub fn bind<'a>(
        &self,
        positionals: &mut dyn Iterator<Item = &'a str>,
        flags: &mut dyn FnMut(&str) -> Option<FlagInput<'a>>,
    ) -> Result<T, CommandError> {
        (self.bind)(positionals, flags)
    }
}

/// Constructor used by derive expansions, not a manual grouping API.
pub const fn generated_args<T>(
    inputs: &'static [PublicInput<'static>],
    bind: GroupBinder<T>,
) -> ArgumentGroup<T> {
    ArgumentGroup { inputs, bind }
}

/// Binds one required positional for generated adapters.
pub fn required_positional<T: core::str::FromStr>(
    name: &str,
    input: Option<&str>,
) -> Result<T, CommandError> {
    parse_required(name, input, "positional argument", "")
}

/// The parser's normalized result for an option seen on the command line.
pub enum FlagInput<'a> {
    /// A switch was supplied without a value.
    Present,
    /// A named option was supplied with its raw value.
    Value(&'a str),
    /// A repeatable named option was supplied with every raw value,
    /// in invocation order.
    Values(&'a [String]),
}

/// Binds a Boolean switch without interpreting text as a Boolean value.
pub fn flag_switch(name: &str, input: Option<FlagInput<'_>>) -> Result<bool, CommandError> {
    match input {
        None => Ok(false),
        Some(FlagInput::Present) => Ok(true),
        Some(FlagInput::Value(_)) | Some(FlagInput::Values(_)) => Err(CommandError::invalid_usage(
            format!("option '--{name}' does not take a value"),
        )),
    }
}

/// Binds one required value-bearing flag for generated adapters.
pub fn required_flag<T: core::str::FromStr>(
    name: &str,
    input: Option<FlagInput<'_>>,
) -> Result<T, CommandError> {
    let value = match input {
        Some(FlagInput::Value(value)) => Some(value),
        Some(FlagInput::Values(_)) => return Err(multiple_occurrences(name)),
        _ => None,
    };
    parse_required(name, value, "option", "--")
}

/// Binds one optional value-bearing flag for generated adapters.
///
/// Absence binds `None`; a supplied value must parse for `T`.
pub fn optional_flag<T: core::str::FromStr>(
    name: &str,
    input: Option<FlagInput<'_>>,
) -> Result<Option<T>, CommandError> {
    match input {
        Some(FlagInput::Value(value)) => value.parse().map(Some).map_err(|_| {
            CommandError::invalid_usage(format!("invalid value for option '--{name}'"))
        }),
        Some(FlagInput::Values(_)) => Err(multiple_occurrences(name)),
        Some(FlagInput::Present) => parse_required::<T>(name, None, "option", "--").map(Some),
        None => Ok(None),
    }
}

/// Binds one value-bearing flag with a declared default.
///
/// Absence parses the default literal; a supplied value must parse for `T`.
pub fn defaulted_flag<T: core::str::FromStr>(
    name: &str,
    default: &str,
    input: Option<FlagInput<'_>>,
) -> Result<T, CommandError> {
    match input {
        Some(FlagInput::Value(value)) => parse_required(name, Some(value), "option", "--"),
        Some(FlagInput::Values(_)) => Err(multiple_occurrences(name)),
        Some(FlagInput::Present) => parse_required(name, None, "option", "--"),
        None => default
            .parse()
            .map_err(|_| CommandError::general(format!("invalid default for option '--{name}'"))),
    }
}

/// Binds every occurrence of a repeatable value-bearing flag.
///
/// Absence binds an empty collection; a supplied value must parse
/// for `T`, and values keep invocation order.
pub fn repeatable_flag<T: core::str::FromStr>(
    name: &str,
    input: Option<FlagInput<'_>>,
) -> Result<Vec<T>, CommandError> {
    match input {
        None => Ok(Vec::new()),
        Some(FlagInput::Value(value)) => value
            .parse()
            .map(|parsed| vec![parsed])
            .map_err(|_| invalid_value(name)),
        Some(FlagInput::Values(values)) => values
            .iter()
            .map(|value| value.parse().map_err(|_| invalid_value(name)))
            .collect(),
        Some(FlagInput::Present) => {
            parse_required::<T>(name, None, "option", "--").map(|parsed| vec![parsed])
        }
    }
}

/// Binds an optional repeatable value-bearing flag.
///
/// Absence binds `None`; any supplied occurrence binds `Some` of the
/// collected values in invocation order.
pub fn optional_repeatable_flag<T: core::str::FromStr>(
    name: &str,
    input: Option<FlagInput<'_>>,
) -> Result<Option<Vec<T>>, CommandError> {
    match input {
        None => Ok(None),
        Some(_) => repeatable_flag(name, input).map(Some),
    }
}

/// Binds a repeatable value-bearing flag with a declared default.
///
/// Absence binds a one-element collection holding the parsed default;
/// explicit occurrences replace the default entirely.
pub fn defaulted_repeatable_flag<T: core::str::FromStr>(
    name: &str,
    default: &str,
    input: Option<FlagInput<'_>>,
) -> Result<Vec<T>, CommandError> {
    match input {
        None => default
            .parse()
            .map(|parsed| vec![parsed])
            .map_err(|_| CommandError::general(format!("invalid default for option '--{name}'"))),
        Some(_) => repeatable_flag(name, input),
    }
}

fn invalid_value(name: &str) -> CommandError {
    CommandError::invalid_usage(format!("invalid value for option '--{name}'"))
}

fn multiple_occurrences(name: &str) -> CommandError {
    CommandError::invalid_usage(format!("option '--{name}' cannot be used multiple times"))
}

pub(crate) fn parse_required<T: core::str::FromStr>(
    name: &str,
    input: Option<&str>,
    kind: &str,
    prefix: &str,
) -> Result<T, CommandError> {
    let input = input
        .ok_or_else(|| CommandError::invalid_usage(format!("missing {kind} '{prefix}{name}'")))?;
    input.parse().map_err(|_| {
        CommandError::invalid_usage(format!("invalid value for {kind} '{prefix}{name}'"))
    })
}
