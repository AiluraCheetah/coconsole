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
        CommandIdentity, CommandMetadata, CommandName, InputKind, PublicInput, SchemaVersion,
        Validation,
    };

    /// Binds one required positional for generated adapters.
    pub fn required_positional<T: core::str::FromStr>(
        name: &str,
        input: Option<&str>,
    ) -> Result<T, CommandError> {
        let input = input.ok_or_else(|| {
            CommandError::invalid_usage(format!("missing positional argument '{name}'"))
        })?;
        input.parse().map_err(|_| {
            CommandError::invalid_usage(format!("invalid value for positional argument '{name}'"))
        })
    }
}
