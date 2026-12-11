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

    /// Whether this spelling is a nonempty CLI token, not an option.
    pub fn is_cli_token(self) -> bool {
        !self.0.is_empty()
            && !self.0.starts_with('-')
            && !self
                .0
                .chars()
                .any(|ch| ch.is_whitespace() || ch.is_control())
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

    /// Matches a CLI token against the effective name or an explicit alias.
    pub fn matches(&self, spelling: &str) -> bool {
        self.spellings().any(|name| name.as_str() == spelling)
    }

    fn spellings(&self) -> impl Iterator<Item = CommandName<'a>> + '_ {
        core::iter::once(self.effective_name).chain(self.aliases.iter().copied())
    }

    /// Optional aliases declared for the command.
    pub const fn aliases(&self) -> &'a [CommandName<'a>] {
        self.aliases
    }
}

/// A spelling assigned more than once within one command scope.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandSpellingCollision<'a> {
    /// The canonical spelling or alias that is duplicated.
    pub spelling: CommandName<'a>,
    /// The source declaration that first used the spelling.
    pub first: CommandName<'a>,
    /// The declaration that introduced the collision.
    pub second: CommandName<'a>,
}

/// Validates canonical names and aliases before a parser uses an effective scope.
///
/// Separate scopes can reuse names. Earlier inferred or annotated names that
/// have been overridden are not reserved unless explicitly retained as aliases.
pub fn validate_command_spellings<'a>(
    commands: &[CommandMetadata<'a>],
) -> Result<(), CommandSpellingCollision<'a>> {
    validate_command_identities(commands.iter().map(CommandMetadata::identity))
}

/// Validates identities that share a scope, including nodes without CLI inputs.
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

/// A single-character short flag for a named option.
///
/// Optional short flags are single-character. Only ASCII alphanumeric
/// characters are accepted.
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
    /// The option consumes one value of the declared Rust type per
    /// occurrence (repeatable options collect every occurrence).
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
        /// Whether an invocation must supply this option explicitly.
        /// Switches and options with a declared default are not required;
        /// an absent optional value binds as `None`.
        required: bool,
        /// Whether the option may occur repeatedly, collecting every
        /// supplied value in invocation order instead of rejecting a
        /// second occurrence. Only value-bearing options may set this.
        repeatable: bool,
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

/// Canonical rules for one named option, independent of a parser or syntax.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FlagRules<'a> {
    default: Option<&'a str>,
    requires: &'a [CommandName<'a>],
    conflicts: &'a [CommandName<'a>],
}

impl<'a> FlagRules<'a> {
    /// Names refer to effective long spellings, without the leading `--`.
    pub const fn new(
        default: Option<&'a str>,
        requires: &'a [CommandName<'a>],
        conflicts: &'a [CommandName<'a>],
    ) -> Self {
        Self {
            default,
            requires,
            conflicts,
        }
    }

    /// The fallback literal for an absent, value-bearing option.
    pub const fn default_value(self) -> Option<&'a str> {
        self.default
    }

    /// Options that must be supplied explicitly with this one.
    pub const fn requires(self) -> &'a [CommandName<'a>] {
        self.requires
    }

    /// Options that cannot be supplied explicitly with this one.
    pub const fn conflicts(self) -> &'a [CommandName<'a>] {
        self.conflicts
    }
}

/// A public command input carried by metadata.
///
/// Injection-only parameters are intentionally absent from this type.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PublicInput<'a> {
    name: CommandName<'a>,
    kind: InputKind<'a>,
    validation: Validation,
    rules: Option<FlagRules<'a>>,
    help: Option<&'a str>,
}

impl<'a> PublicInput<'a> {
    /// Creates a public input description.
    pub const fn new(name: CommandName<'a>, kind: InputKind<'a>, validation: Validation) -> Self {
        Self {
            name,
            kind,
            validation,
            rules: None,
            help: None,
        }
    }

    /// Attaches declared flag rules for effective metadata consumers.
    pub const fn with_flag_rules(mut self, rules: FlagRules<'a>) -> Self {
        self.rules = Some(rules);
        self
    }

    /// Attaches author-declared help text for this input.
    pub const fn with_help(mut self, help: &'a str) -> Self {
        self.help = Some(help);
        self
    }

    /// Author-declared help text for this input, if any.
    pub const fn help(&self) -> Option<&'a str> {
        self.help
    }

    /// Rules authored for this option, if any.
    pub const fn flag_rules(&self) -> Option<FlagRules<'a>> {
        self.rules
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

/// Returns the first collision among the effective inputs of a command.
///
/// Group labels are structural; their members share the enclosing CLI scope.
pub const fn first_input_collision<'a>(
    inputs: &'a [PublicInput<'a>],
) -> Option<InputCollision<'a>> {
    let mut i = 0;
    while i < inputs.len() {
        let current = inputs[i];
        let local = match current.kind() {
            InputKind::Group { members } => first_input_collision(members),
            _ => self_alias_collision(current),
        };
        if local.is_some() {
            return local;
        }
        let earlier = collision_with_previous(inputs, i);
        if earlier.is_some() {
            return earlier;
        }
        i += 1;
    }
    None
}

/// Returns the first collision between local inputs and inherited options.
///
/// The caller validates each set independently before calling this function.
/// Local and inherited inputs share the same spelling channels and grouped-input
/// rules.
pub fn first_inherited_input_collision<'a>(
    local: &'a [PublicInput<'a>],
    inherited: &'a [PublicInput<'a>],
) -> Option<InputCollision<'a>> {
    local.iter().find_map(|current| {
        inherited
            .iter()
            .find_map(|option| overlap(*current, *option))
    })
}

/// Tests one declaration against earlier declarations in the same command scope.
pub const fn input_conflicts_with_previous(inputs: &[PublicInput<'_>], index: usize) -> bool {
    index < inputs.len() && collision_with_previous(inputs, index).is_some()
}

const fn collision_with_previous<'a>(
    inputs: &'a [PublicInput<'a>],
    index: usize,
) -> Option<InputCollision<'a>> {
    let mut previous = 0;
    while previous < index {
        let collision = overlap(inputs[index], inputs[previous]);
        if collision.is_some() {
            return collision;
        }
        previous += 1;
    }
    None
}

const fn overlap<'a>(a: PublicInput<'a>, b: PublicInput<'a>) -> Option<InputCollision<'a>> {
    if let InputKind::Group { members } = a.kind() {
        let mut i = 0;
        while i < members.len() {
            let collision = overlap(members[i], b);
            if collision.is_some() {
                return collision;
            }
            i += 1;
        }
        return None;
    }
    if let InputKind::Group { members } = b.kind() {
        let mut i = 0;
        while i < members.len() {
            let collision = overlap(a, members[i]);
            if collision.is_some() {
                return collision;
            }
            i += 1;
        }
        return None;
    }
    let a_name = a.name().as_str();
    let b_name = b.name().as_str();
    if str_eq(a_name, b_name) {
        return Some(InputCollision {
            kind: InputCollisionKind::DuplicateName,
            name: a_name,
        });
    }
    if aliases_contain(b.kind(), a_name) {
        return Some(InputCollision {
            kind: InputCollisionKind::NameConflictsWithAlias,
            name: a_name,
        });
    }
    if let InputKind::Flag { short, aliases, .. } = a.kind() {
        let mut i = 0;
        while i < aliases.len() {
            let alias = aliases[i].as_str();
            if str_eq(alias, b_name) {
                return Some(InputCollision {
                    kind: InputCollisionKind::NameConflictsWithAlias,
                    name: alias,
                });
            }
            if aliases_contain(b.kind(), alias) {
                return Some(InputCollision {
                    kind: InputCollisionKind::DuplicateAlias,
                    name: alias,
                });
            }
            i += 1;
        }
        if let (
            Some(short),
            InputKind::Flag {
                short: Some(earlier),
                ..
            },
        ) = (short, b.kind())
            && short.get() == earlier.get()
        {
            return Some(InputCollision {
                kind: InputCollisionKind::DuplicateShort,
                name: a_name,
            });
        }
    }
    None
}

const fn self_alias_collision(input: PublicInput<'_>) -> Option<InputCollision<'_>> {
    if let InputKind::Flag { aliases, .. } = input.kind() {
        let mut i = 0;
        while i < aliases.len() {
            let alias = aliases[i].as_str();
            let mut j = 0;
            while j < i {
                if str_eq(alias, aliases[j].as_str()) {
                    return Some(InputCollision {
                        kind: InputCollisionKind::DuplicateAlias,
                        name: alias,
                    });
                }
                j += 1;
            }
            if str_eq(alias, input.name().as_str()) {
                return Some(InputCollision {
                    kind: InputCollisionKind::NameConflictsWithAlias,
                    name: alias,
                });
            }
            i += 1;
        }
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

/// Descriptor of the framework-reserved machine-output flag (`--json`).
///
/// Plain parser-neutral data (SPEC-16, #20): the facade parser projects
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
    identity: CommandIdentity<'a>,
    schema_version: SchemaVersion,
    inputs: &'a [PublicInput<'a>],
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
    /// (`#[command(machine = false)]`, SPEC-16): when set, the resolved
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
mod tests;
