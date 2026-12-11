//! Shared fixtures for this crate's unit tests: the schema version
//! carried by metadata fixtures and the input builders they share.

use crate::metadata::{CommandName, FlagMode, InputKind, PublicInput, SchemaVersion, Validation};

/// Schema version used by the metadata fixtures.
pub(crate) const SCHEMA_V1: SchemaVersion = SchemaVersion::new(1);

/// A positional input with the given name.
pub(crate) fn pos_input(name: &str) -> PublicInput<'_> {
    PublicInput::new(
        CommandName::new(name),
        InputKind::Positional,
        Validation::None,
    )
}

/// A required flag input with the given name and aliases.
pub(crate) fn flag_input<'a>(name: &'a str, aliases: &'a [CommandName<'a>]) -> PublicInput<'a> {
    PublicInput::new(
        CommandName::new(name),
        InputKind::Flag {
            mode: FlagMode::Value,
            repeatable: false,
            short: None,
            aliases,
            required: true,
        },
        Validation::None,
    )
}
