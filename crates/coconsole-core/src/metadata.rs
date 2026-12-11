//! Canonical command metadata contracts.
//!
//! These types carry effective command identity and public inputs without
//! choosing serialization, parser, or runtime representation.
//!
//! Split by responsibility: `name` (command naming and spelling
//! validation), `input` (public input declarations), and `collision`
//! (input-collision detection). This module root keeps the schema
//! version, the built-in JSON flag input, and the `CommandMetadata`
//! aggregate.

mod collision;
mod input;
mod name;

pub use collision::{
    InputCollision, InputCollisionKind, first_inherited_input_collision, first_input_collision,
    input_conflicts_with_previous,
};
pub use input::{FlagMode, FlagRules, InputKind, PublicInput, ShortFlag, Validation};
pub use name::{
    CommandIdentity, CommandName, CommandSpellingCollision, validate_command_identities,
    validate_command_spellings,
};

/// Independent version for machine-readable metadata/schema contracts.
///
/// This is not coupled to crate or workspace release versions.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct SchemaVersion(u16);

impl SchemaVersion {
    /// Creates a machine-schema version.
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    /// The numeric version value.
    pub const fn get(self) -> u16 {
        self.0
    }
}

/// Descriptor of the framework-reserved machine-output flag (`--json`).
///
/// Plain parser-neutral data: the facade parser projects
/// this built-in switch input onto every scope when the facade `json`
/// feature is enabled, collects its presence on the normalized
/// invocation, and reserves the spelling against application inputs.
/// It binds to no handler parameter and never enters the bindable
/// options map.
pub const JSON_FLAG_INPUT: PublicInput<'static> = PublicInput::new(
    CommandName::new("json"),
    InputKind::Flag {
        mode: FlagMode::Switch,
        short: None,
        aliases: &[],
        required: false,
        repeatable: false,
    },
    Validation::None,
);

/// Canonical metadata shared by parser, help, completion, and introspection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandMetadata<'a> {
    /// Canonical command identity.
    identity: CommandIdentity<'a>,
    /// The independent machine-schema version.
    schema_version: SchemaVersion,
    /// Ordered public inputs, excluding injected parameters.
    inputs: &'a [PublicInput<'a>],
    /// Whether this leaf refuses machine output mode.
    machine_disabled: bool,
}

impl<'a> CommandMetadata<'a> {
    /// Creates canonical command metadata.
    pub const fn new(
        identity: CommandIdentity<'a>,
        schema_version: SchemaVersion,
        inputs: &'a [PublicInput<'a>],
    ) -> Self {
        Self {
            identity,
            schema_version,
            inputs,
            machine_disabled: false,
        }
    }

    /// Declares whether this leaf refuses machine output mode
    /// (`#[command(machine = false)]`): when set, the resolved
    /// mode is text whatever the per-call and global layers select.
    /// Defaults to `false` for every declaration that does not opt out.
    pub const fn with_machine_disabled(mut self, disabled: bool) -> Self {
        self.machine_disabled = disabled;
        self
    }

    /// Whether this leaf declared `machine = false`.
    pub const fn machine_disabled(&self) -> bool {
        self.machine_disabled
    }

    /// Applies naming choices to declaration metadata with its inferred name.
    ///
    /// Registration takes precedence over the annotation and the already
    /// generated kebab-case name. The original declaration name remains
    /// available for diagnostics. No displaced name becomes an implicit alias.
    /// An explicit alias list is used as-is; otherwise retain declaration aliases.
    pub const fn resolve_names(
        mut self,
        annotation: Option<CommandName<'a>>,
        registration: Option<CommandName<'a>>,
        aliases: Option<&'a [CommandName<'a>]>,
    ) -> Self {
        let effective = match (registration, annotation) {
            (Some(name), _) | (None, Some(name)) => name,
            (None, None) => self.identity.effective_name(),
        };
        let aliases = match aliases {
            Some(explicit) => explicit,
            None => self.identity.aliases(),
        };
        self.identity = CommandIdentity::new(self.identity.declared_name(), effective, aliases);
        self
    }

    /// Canonical command identity.
    pub const fn identity(&self) -> &CommandIdentity<'a> {
        &self.identity
    }

    /// The independent machine-schema version.
    pub const fn schema_version(&self) -> SchemaVersion {
        self.schema_version
    }

    /// Ordered public inputs, excluding injected parameters.
    pub const fn inputs(&self) -> &'a [PublicInput<'a>] {
        self.inputs
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CommandIdentity, CommandMetadata, CommandName, FlagMode, InputKind, PublicInput, ShortFlag,
        Validation,
    };
    use crate::command::CommandDeclaration;
    use crate::test_support::SCHEMA_V1;

    #[test]
    fn metadata_can_be_carried_as_command_declaration() {
        const INPUTS: &[PublicInput<'static>] = &[PublicInput::new(
            CommandName::new("tag"),
            InputKind::Flag {
                mode: FlagMode::Value,
                repeatable: false,
                short: Some(match ShortFlag::new('t') {
                    Some(value) => value,
                    None => panic!("valid short"),
                }),
                aliases: &[],
                required: true,
            },
            Validation::CustomUnrepresentable,
        )];
        static META: CommandMetadata<'static> = CommandMetadata::new(
            CommandIdentity::new(
                CommandName::new("render-declaration"),
                CommandName::new("render"),
                &[CommandName::new("r")],
            ),
            SCHEMA_V1,
            INPUTS,
        );
        static DECLARATION: CommandDeclaration<CommandMetadata<'static>> =
            CommandDeclaration::new(META);

        assert_eq!(
            DECLARATION.meta().identity().declared_name().as_str(),
            "render-declaration"
        );
        assert_eq!(
            DECLARATION.meta().identity().effective_name().as_str(),
            "render"
        );
        assert_eq!(DECLARATION.meta().inputs()[0].name().as_str(), "tag");
        assert_eq!(
            DECLARATION.meta().inputs()[0].validation(),
            Validation::CustomUnrepresentable
        );
    }

    #[test]
    fn machine_disabled_defaults_false_and_the_json_descriptor_is_a_plain_switch() {
        let name = CommandName::new("render");
        let metadata = CommandMetadata::new(CommandIdentity::new(name, name, &[]), SCHEMA_V1, &[]);
        assert!(!metadata.machine_disabled());
        assert!(metadata.with_machine_disabled(true).machine_disabled());
        assert!(!metadata.with_machine_disabled(false).machine_disabled());

        let flag = super::JSON_FLAG_INPUT;
        assert_eq!(flag.name().as_str(), "json");
        assert!(matches!(
            flag.kind(),
            InputKind::Flag {
                mode: FlagMode::Switch,
                short: None,
                required: false,
                repeatable: false,
                ..
            }
        ));
    }
}
