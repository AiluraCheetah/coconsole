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
pub use name::{CommandIdentity, CommandName, CommandSpellingCollision};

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

/// Validates canonical names and aliases before a parser uses an effective scope.
///
/// Separate scopes can reuse names. Earlier inferred or annotated names that
/// have been overridden are not reserved unless explicitly retained as aliases.
///
/// # Errors
///
/// Returns the first [`CommandSpellingCollision`] found in declaration
/// order.
pub fn validate_command_spellings<'a>(
    commands: &[CommandMetadata<'a>],
) -> Result<(), CommandSpellingCollision<'a>> {
    validate_command_identities(commands.iter().map(CommandMetadata::identity))
}

/// Validates identities that share a scope, including nodes without CLI inputs.
///
/// # Errors
///
/// Returns the first [`CommandSpellingCollision`] found in declaration
/// order.
pub fn validate_command_identities<'a, 'm>(
    identities: impl Iterator<Item = &'m CommandIdentity<'a>> + Clone,
) -> Result<(), CommandSpellingCollision<'a>>
where
    'a: 'm,
{
    for (index, current) in identities.clone().enumerate() {
        for (number, spelling) in current.spellings().enumerate() {
            let earlier = if current
                .spellings()
                .take(number)
                .any(|earlier| earlier == spelling)
            {
                Some(current)
            } else {
                identities
                    .clone()
                    .take(index)
                    .find(|earlier| earlier.matches(spelling.as_str()))
            };
            if let Some(earlier) = earlier {
                return Err(CommandSpellingCollision {
                    spelling,
                    first: earlier.declared_name(),
                    second: current.declared_name(),
                });
            }
        }
    }
    Ok(())
}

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
    use super::{validate_command_identities, validate_command_spellings};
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

    #[test]
    fn validate_identities_rejects_self_and_cross_identity_collisions() {
        let dup_aliases = [CommandName::new("ship"), CommandName::new("ship")];
        let self_colliding = CommandIdentity::new(
            CommandName::new("deploy"),
            CommandName::new("deploy"),
            &dup_aliases,
        );
        let err = validate_command_identities(std::iter::once(&self_colliding))
            .expect_err("duplicate alias within one identity");
        assert_eq!(err.spelling.as_str(), "ship");
        assert_eq!(err.first.as_str(), "deploy");
        assert_eq!(err.second.as_str(), "deploy");

        let aliases = [CommandName::new("ship")];
        let first = CommandIdentity::new(
            CommandName::new("deploy-src"),
            CommandName::new("deploy"),
            &aliases,
        );
        let second =
            CommandIdentity::new(CommandName::new("ship-src"), CommandName::new("ship"), &[]);
        let err = validate_command_identities([&first, &second].iter().copied())
            .expect_err("alias of first collides with effective name of second");
        assert_eq!(err.spelling.as_str(), "ship");
        assert_eq!(err.first.as_str(), "deploy-src");
        assert_eq!(err.second.as_str(), "ship-src");

        let a = CommandIdentity::new(CommandName::new("build"), CommandName::new("build"), &[]);
        let b = CommandIdentity::new(CommandName::new("test"), CommandName::new("test"), &[]);
        assert!(validate_command_identities([&a, &b].iter().copied()).is_ok());
    }

    #[test]
    fn validate_command_spellings_rejects_duplicate_effective_names() {
        let meta = |declared: &'static str, effective: &'static str| {
            CommandMetadata::new(
                CommandIdentity::new(CommandName::new(declared), CommandName::new(effective), &[]),
                SCHEMA_V1,
                &[],
            )
        };
        let first = meta("deploy-src", "deploy");
        let second = meta("ship-src", "deploy");
        let err =
            validate_command_spellings(&[first, second]).expect_err("duplicate effective name");
        assert_eq!(err.spelling.as_str(), "deploy");
        assert_eq!(err.first.as_str(), "deploy-src");
        assert_eq!(err.second.as_str(), "ship-src");

        let a = meta("build", "build");
        let b = meta("test", "test");
        assert!(validate_command_spellings(&[a, b]).is_ok());
    }
}
