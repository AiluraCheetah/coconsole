//! Public declarative facade for Coconsole.

pub use coconsole_macros::command;

#[doc(hidden)]
pub mod __internal {
    //! Coordinated generated-code ABI; not a supported extension API.
    //!
    //! This module exposes the minimum command contract needed by code
    //! generated from declarative command annotations. Its path and contents
    //! are coordinated with the macro implementation and may change without a
    //! semver-stable manual-API guarantee.

    pub use coconsole_core::command::{
        AsyncCommand, AsyncInvoker, CommandDeclaration, ExecutionMode, SyncCommand, SyncInvoker,
    };
    pub use coconsole_core::error::CommandError;
    pub use coconsole_core::metadata::{
        CommandIdentity, CommandMetadata, CommandName, FlagMode, InputKind, PublicInput,
        SchemaVersion, ShortFlag, Validation,
    };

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
    }

    /// Binds a Boolean switch without interpreting text as a Boolean value.
    pub fn flag_switch(name: &str, input: Option<FlagInput<'_>>) -> Result<bool, CommandError> {
        match input {
            None => Ok(false),
            Some(FlagInput::Present) => Ok(true),
            Some(FlagInput::Value(_)) => Err(CommandError::invalid_usage(format!(
                "option '--{name}' does not take a value"
            ))),
        }
    }

    /// Binds one required value-bearing flag for generated adapters.
    pub fn required_flag<T: core::str::FromStr>(
        name: &str,
        input: Option<FlagInput<'_>>,
    ) -> Result<T, CommandError> {
        let value = match input {
            Some(FlagInput::Value(value)) => Some(value),
            _ => None,
        };
        parse_required(name, value, "option", "--")
    }

    fn parse_required<T: core::str::FromStr>(
        name: &str,
        input: Option<&str>,
        kind: &str,
        prefix: &str,
    ) -> Result<T, CommandError> {
        let input = input.ok_or_else(|| {
            CommandError::invalid_usage(format!("missing {kind} '{prefix}{name}'"))
        })?;
        input.parse().map_err(|_| {
            CommandError::invalid_usage(format!("invalid value for {kind} '{prefix}{name}'"))
        })
    }
}
