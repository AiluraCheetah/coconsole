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

/// A single-character short flag for a named option.
///
/// The spec requires optional short flags to be single-character. Only ASCII
/// alphanumeric characters are accepted.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct ShortFlag(char);

impl ShortFlag {
    /// Creates a short flag when `value` is one ASCII alphanumeric character.
    pub const fn new(value: char) -> Option<Self> {
        if value.is_ascii_alphanumeric() {
            Some(Self(value))
        } else {
            None
        }
    }

    /// The short flag character.
    pub const fn get(self) -> char {
        self.0
    }
}

/// How a named option is presented to the parser.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FlagMode {
    /// Presence is true; omission is false. It consumes no value.
    Switch,
    /// The option consumes one value of the declared Rust type.
    Value,
}

/// The source kind of a public command input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputKind<'a> {
    /// A positional input (`#[arg]`).
    Positional,
    /// A named option (`#[flag]`).
    Flag {
        /// Whether this option consumes a value.
        mode: FlagMode,
        /// Optional single-character short.
        short: Option<ShortFlag>,
        /// Optional aliases for the named option.
        aliases: &'a [CommandName<'a>],
    },
    /// An explicit grouped-input declaration (`#[args]`).
    Group {
        /// Ordered public members declared inside the group.
        members: &'a [PublicInput<'a>],
    },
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
    kind: InputKind<'a>,
    validation: Validation,
}

impl<'a> PublicInput<'a> {
    /// Creates a public input description.
    pub const fn new(name: CommandName<'a>, kind: InputKind<'a>, validation: Validation) -> Self {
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
    pub const fn kind(&self) -> InputKind<'a> {
        self.kind
    }

    /// The representability of validation for this input.
    pub const fn validation(&self) -> Validation {
        self.validation
    }
}

/// A collision detected while validating public input declarations.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InputCollision<'a> {
    kind: InputCollisionKind,
    name: &'a str,
}

impl<'a> InputCollision<'a> {
    /// The kind of collision.
    pub const fn kind(&self) -> InputCollisionKind {
        self.kind
    }

    /// The colliding name or short flag.
    pub const fn name(&self) -> &'a str {
        self.name
    }
}

/// The kind of collision between public input declarations.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum InputCollisionKind {
    /// Two inputs share the same effective name.
    DuplicateName,
    /// An alias conflicts with a name or another alias.
    DuplicateAlias,
    /// Two named options share the same short flag.
    DuplicateShort,
    /// A name conflicts with an alias.
    NameConflictsWithAlias,
}

/// Returns the first collision found in the effective scope of `inputs`.
///
/// The check rejects duplicate names, duplicate aliases, alias/name conflicts,
/// and duplicate short flags without silently shadowing any declaration.
/// Group members are checked within their own group scope.
pub fn first_input_collision<'a>(inputs: &'a [PublicInput<'a>]) -> Option<InputCollision<'a>> {
    let mut i = 0;
    while i < inputs.len() {
        let current = &inputs[i];
        let current_name = current.name().as_str();

        // Check name against previous names and aliases.
        let mut j = 0;
        while j < i {
            let previous = &inputs[j];
            if str_eq(current_name, previous.name().as_str()) {
                return Some(InputCollision {
                    kind: InputCollisionKind::DuplicateName,
                    name: current_name,
                });
            }
            if aliases_contain(previous.kind(), current_name) {
                return Some(InputCollision {
                    kind: InputCollisionKind::NameConflictsWithAlias,
                    name: current_name,
                });
            }
            j += 1;
        }

        // Check current aliases and short against previous inputs.
        if let InputKind::Flag { short, aliases, .. } = current.kind() {
            let mut a = 0;
            while a < aliases.len() {
                let alias = aliases[a].as_str();
                let mut j = 0;
                while j < i {
                    let previous = &inputs[j];
                    if str_eq(alias, previous.name().as_str()) {
                        return Some(InputCollision {
                            kind: InputCollisionKind::NameConflictsWithAlias,
                            name: alias,
                        });
                    }
                    if aliases_contain(previous.kind(), alias) {
                        return Some(InputCollision {
                            kind: InputCollisionKind::DuplicateAlias,
                            name: alias,
                        });
                    }
                    j += 1;
                }
                // alias vs earlier aliases in same input
                let mut b = 0;
                while b < a {
                    if str_eq(alias, aliases[b].as_str()) {
                        return Some(InputCollision {
                            kind: InputCollisionKind::DuplicateAlias,
                            name: alias,
                        });
                    }
                    b += 1;
                }
                // alias vs current name
                if str_eq(alias, current_name) {
                    return Some(InputCollision {
                        kind: InputCollisionKind::NameConflictsWithAlias,
                        name: alias,
                    });
                }
                a += 1;
            }

            if let Some(short) = short {
                let mut j = 0;
                while j < i {
                    if let InputKind::Flag {
                        short: Some(prev_short),
                        ..
                    } = inputs[j].kind()
                        && prev_short.get() == short.get()
                    {
                        return Some(InputCollision {
                            kind: InputCollisionKind::DuplicateShort,
                            name: current_name,
                        });
                    }
                    j += 1;
                }
            }
        }

        // Validate group members in their own scope.
        if let InputKind::Group { members } = current.kind()
            && let Some(collision) = first_input_collision(members)
        {
            return Some(collision);
        }

        i += 1;
    }
    None
}

const fn str_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

const fn aliases_contain(kind: InputKind<'_>, name: &str) -> bool {
    if let InputKind::Flag { aliases, .. } = kind {
        let mut i = 0;
        while i < aliases.len() {
            if str_eq(aliases[i].as_str(), name) {
                return true;
            }
            i += 1;
        }
    }
    false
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
        CommandIdentity, CommandMetadata, CommandName, FlagMode, InputCollisionKind, InputKind,
        PublicInput, SchemaVersion, ShortFlag, Validation, first_input_collision,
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
    fn metadata_distinguishes_positions_named_flags_and_explicit_group() {
        const GROUP_MEMBERS: &[PublicInput<'static>] = &[PublicInput::new(
            CommandName::new("out"),
            InputKind::Flag {
                mode: FlagMode::Value,
                short: None,
                aliases: &[],
            },
            Validation::None,
        )];

        const INPUTS: &[PublicInput<'static>] = &[
            PublicInput::new(
                CommandName::new("name"),
                InputKind::Positional,
                Validation::None,
            ),
            PublicInput::new(
                CommandName::new("verbose"),
                InputKind::Flag {
                    mode: FlagMode::Value,
                    short: Some(ShortFlag::new('v').unwrap()),
                    aliases: &[CommandName::new("loud")],
                },
                Validation::None,
            ),
            PublicInput::new(
                CommandName::new("output"),
                InputKind::Group {
                    members: GROUP_MEMBERS,
                },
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
        assert_eq!(names, vec!["name", "verbose", "output"]);

        assert_eq!(metadata.inputs()[0].kind(), InputKind::Positional);

        match metadata.inputs()[1].kind() {
            InputKind::Flag { short, aliases, .. } => {
                assert_eq!(short.unwrap().get(), 'v');
                assert_eq!(aliases.len(), 1);
                assert_eq!(aliases[0].as_str(), "loud");
            }
            other => panic!("expected named flag, got {other:?}"),
        }

        match metadata.inputs()[2].kind() {
            InputKind::Group { members } => {
                assert_eq!(members.len(), 1);
                assert_eq!(members[0].name().as_str(), "out");
            }
            other => panic!("expected explicit group, got {other:?}"),
        }
    }

    #[test]
    fn public_input_payload_contains_no_injected_types() {
        // The API only represents public CLI inputs (positional/flag/group).
        // There is no variant or field for injected parameters.
        const INPUTS: &[PublicInput<'static>] = &[
            PublicInput::new(
                CommandName::new("name"),
                InputKind::Positional,
                Validation::None,
            ),
            PublicInput::new(
                CommandName::new("verbose"),
                InputKind::Flag {
                    mode: FlagMode::Value,
                    short: Some(ShortFlag::new('v').unwrap()),
                    aliases: &[],
                },
                Validation::None,
            ),
        ];

        let metadata = CommandMetadata::new(
            CommandIdentity::new(CommandName::new("cmd"), CommandName::new("cmd"), &[]),
            SCHEMA_V1,
            INPUTS,
        );

        assert!(metadata.inputs().iter().all(|input| matches!(
            input.kind(),
            InputKind::Positional | InputKind::Flag { .. } | InputKind::Group { .. }
        )));
    }

    #[test]
    fn duplicate_names_are_rejected_without_shadowing() {
        const INPUTS: &[PublicInput<'static>] = &[
            PublicInput::new(
                CommandName::new("name"),
                InputKind::Positional,
                Validation::None,
            ),
            PublicInput::new(
                CommandName::new("name"),
                InputKind::Positional,
                Validation::None,
            ),
        ];

        let collision = first_input_collision(INPUTS).expect("collision");
        assert_eq!(collision.kind(), InputCollisionKind::DuplicateName);
        assert_eq!(collision.name(), "name");
    }

    #[test]
    fn duplicate_short_flags_are_rejected_without_shadowing() {
        const INPUTS: &[PublicInput<'static>] = &[
            PublicInput::new(
                CommandName::new("verbose"),
                InputKind::Flag {
                    mode: FlagMode::Value,
                    short: Some(ShortFlag::new('v').unwrap()),
                    aliases: &[],
                },
                Validation::None,
            ),
            PublicInput::new(
                CommandName::new("version"),
                InputKind::Flag {
                    mode: FlagMode::Value,
                    short: Some(ShortFlag::new('v').unwrap()),
                    aliases: &[],
                },
                Validation::None,
            ),
        ];

        let collision = first_input_collision(INPUTS).expect("collision");
        assert_eq!(collision.kind(), InputCollisionKind::DuplicateShort);
    }

    #[test]
    fn alias_name_collisions_are_rejected_without_shadowing() {
        const INPUTS: &[PublicInput<'static>] = &[
            PublicInput::new(
                CommandName::new("verbose"),
                InputKind::Flag {
                    mode: FlagMode::Value,
                    short: None,
                    aliases: &[CommandName::new("name")],
                },
                Validation::None,
            ),
            PublicInput::new(
                CommandName::new("name"),
                InputKind::Positional,
                Validation::None,
            ),
        ];

        let collision = first_input_collision(INPUTS).expect("collision");
        assert_eq!(collision.kind(), InputCollisionKind::NameConflictsWithAlias);
        assert_eq!(collision.name(), "name");
    }

    #[test]
    fn short_flag_rejects_non_single_character_cli_forms() {
        assert!(ShortFlag::new('v').is_some());
        assert!(ShortFlag::new('1').is_some());
        assert!(ShortFlag::new('-').is_none());
        assert!(ShortFlag::new(' ').is_none());
        assert!(ShortFlag::new('é').is_none());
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
        const INPUTS: &[PublicInput<'static>] = &[PublicInput::new(
            CommandName::new("tag"),
            InputKind::Flag {
                mode: FlagMode::Value,
                short: Some(match ShortFlag::new('t') {
                    Some(value) => value,
                    None => panic!("valid short"),
                }),
                aliases: &[],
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
}
