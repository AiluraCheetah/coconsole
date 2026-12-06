//! Canonical command metadata contracts.
//!
//! These types carry effective command identity and public inputs without
//! choosing serialization, parser, or runtime representation.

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

/// A command name as declared or resolved.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct CommandName<'a>(&'a str);

impl<'a> CommandName<'a> {
    /// Wraps a command name.
    pub const fn new(value: &'a str) -> Self {
        Self(value)
    }

    /// The name as text.
    pub const fn as_str(self) -> &'a str {
        self.0
    }
}

impl AsRef<str> for CommandName<'_> {
    fn as_ref(&self) -> &str {
        self.0
    }
}

/// Canonical command identity after explicit composition.
///
/// The declared name and effective name are both preserved: declaration keeps
/// the authored source identity, while the effective name is the one used by
/// parser/help/introspection surfaces.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandIdentity<'a> {
    declared_name: CommandName<'a>,
    effective_name: CommandName<'a>,
    aliases: &'a [CommandName<'a>],
}

impl<'a> CommandIdentity<'a> {
    /// Creates a command identity.
    pub const fn new(
        declared_name: CommandName<'a>,
        effective_name: CommandName<'a>,
        aliases: &'a [CommandName<'a>],
    ) -> Self {
        Self {
            declared_name,
            effective_name,
            aliases,
        }
    }

    /// The name present in the declaration before resolution.
    pub const fn declared_name(&self) -> CommandName<'a> {
        self.declared_name
    }

    /// The name used by parsing, help, and introspection.
    pub const fn effective_name(&self) -> CommandName<'a> {
        self.effective_name
    }

    /// Optional aliases declared for the command.
    pub const fn aliases(&self) -> &'a [CommandName<'a>] {
        self.aliases
    }
}

/// The source kind of a public command input.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum InputKind {
    /// A positional input (`#[arg]`).
    Positional,
    /// A named flag/option (`#[flag]`).
    Flag,
    /// An explicit grouped input declaration (`#[args]`).
    Group,
}

/// Whether a validation rule can be represented by machine metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Validation {
    /// The validation has no custom rule beyond representable metadata.
    None,
    /// A custom validator exists but cannot be represented faithfully.
    CustomUnrepresentable,
}

/// A public command input carried by metadata.
///
/// Injection-only parameters are intentionally absent from this type.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PublicInput<'a> {
    name: CommandName<'a>,
    kind: InputKind,
    validation: Validation,
}

impl<'a> PublicInput<'a> {
    /// Creates a public input description.
    pub const fn new(name: CommandName<'a>, kind: InputKind, validation: Validation) -> Self {
        Self {
            name,
            kind,
            validation,
        }
    }

    /// The effective public name of this input.
    pub const fn name(&self) -> CommandName<'a> {
        self.name
    }

    /// The declared input kind.
    pub const fn kind(&self) -> InputKind {
        self.kind
    }

    /// The representability of validation for this input.
    pub const fn validation(&self) -> Validation {
        self.validation
    }
}

/// Canonical metadata shared by parser, help, completion, and introspection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandMetadata<'a> {
    identity: CommandIdentity<'a>,
    schema_version: SchemaVersion,
    inputs: &'a [PublicInput<'a>],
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
        }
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
        CommandIdentity, CommandMetadata, CommandName, InputKind, PublicInput, SchemaVersion,
        Validation,
    };
    use crate::command::CommandDeclaration;

    const SCHEMA_V1: SchemaVersion = SchemaVersion::new(1);

    #[test]
    fn identity_preserves_declared_and_effective_names_and_aliases() {
        let aliases = [CommandName::new("r")];
        let identity = CommandIdentity::new(
            CommandName::new("render-declaration"),
            CommandName::new("render"),
            &aliases,
        );

        assert_eq!(identity.declared_name().as_str(), "render-declaration");
        assert_eq!(identity.effective_name().as_str(), "render");
        assert_eq!(identity.aliases().len(), 1);
        assert_eq!(identity.aliases()[0].as_str(), "r");
    }

    #[test]
    fn metadata_carries_ordered_public_inputs_without_injection_types() {
        const INPUTS: &[PublicInput<'static>] = &[
            PublicInput::new(
                CommandName::new("name"),
                InputKind::Positional,
                Validation::None,
            ),
            PublicInput::new(
                CommandName::new("verbose"),
                InputKind::Flag,
                Validation::None,
            ),
            PublicInput::new(
                CommandName::new("output"),
                InputKind::Group,
                Validation::CustomUnrepresentable,
            ),
        ];

        let metadata = CommandMetadata::new(
            CommandIdentity::new(CommandName::new("greet"), CommandName::new("greet"), &[]),
            SCHEMA_V1,
            INPUTS,
        );

        let names: Vec<&str> = metadata
            .inputs()
            .iter()
            .map(|i| i.name().as_str())
            .collect();
        let kinds: Vec<InputKind> = metadata.inputs().iter().map(|i| i.kind()).collect();

        assert_eq!(names, vec!["name", "verbose", "output"]);
        assert_eq!(
            kinds,
            vec![InputKind::Positional, InputKind::Flag, InputKind::Group]
        );
        assert_eq!(
            metadata.inputs()[2].validation(),
            Validation::CustomUnrepresentable
        );
    }

    #[test]
    fn schema_version_is_independent_metadata() {
        let metadata = CommandMetadata::new(
            CommandIdentity::new(CommandName::new("a"), CommandName::new("a"), &[]),
            SchemaVersion::new(7),
            &[],
        );

        assert_eq!(metadata.schema_version().get(), 7);
    }

    #[test]
    fn metadata_can_be_carried_as_command_declaration() {
        static META: CommandMetadata<'static> = CommandMetadata::new(
            CommandIdentity::new(
                CommandName::new("render-declaration"),
                CommandName::new("render"),
                &[CommandName::new("r")],
            ),
            SCHEMA_V1,
            &[PublicInput::new(
                CommandName::new("tag"),
                InputKind::Flag,
                Validation::CustomUnrepresentable,
            )],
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
}
