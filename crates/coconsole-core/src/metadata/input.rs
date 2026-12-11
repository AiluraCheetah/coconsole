//! Public input declarations: kinds, flag rules, and validation.

use super::name::CommandName;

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
    /// The declared default value, when any.
    default: Option<&'a str>,
    /// Options that must also be present when this one is used.
    requires: &'a [CommandName<'a>],
    /// Options that must not be present when this one is used.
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
    /// The effective public name of this input.
    name: CommandName<'a>,
    /// The declared input kind.
    kind: InputKind<'a>,
    /// The representability validation for this input.
    validation: Validation,
    /// Author-declared rules for this option, when it is a flag.
    rules: Option<FlagRules<'a>>,
    /// Author-declared help text, when any.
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

#[cfg(test)]
mod tests {
    use super::super::{
        CommandIdentity, CommandMetadata, CommandName, FlagMode, FlagRules, InputKind, PublicInput,
        ShortFlag, Validation,
    };
    use crate::test_support::{SCHEMA_V1, flag_input};

    #[test]
    fn metadata_distinguishes_positions_named_flags_and_explicit_group() {
        const GROUP_MEMBERS: &[PublicInput<'static>] = &[PublicInput::new(
            CommandName::new("out"),
            InputKind::Flag {
                mode: FlagMode::Value,
                repeatable: false,
                short: None,
                aliases: &[],
                required: true,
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
                    repeatable: false,
                    short: Some(ShortFlag::new('v').unwrap()),
                    aliases: &[CommandName::new("loud")],
                    required: true,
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
    fn short_flag_rejects_non_single_character_cli_forms() {
        assert!(ShortFlag::new('v').is_some());
        assert!(ShortFlag::new('1').is_some());
        assert!(ShortFlag::new('-').is_none());
        assert!(ShortFlag::new(' ').is_none());
        assert!(ShortFlag::new('é').is_none());
    }

    #[test]
    fn flag_rules_default_and_input_attachment_are_exact() {
        let rules = FlagRules::new(Some("4"), &[], &[]);
        assert_eq!(rules.default_value(), Some("4"));
        assert_eq!(FlagRules::new(None, &[], &[]).default_value(), None);

        let plain = flag_input("count", &[]);
        assert_eq!(plain.flag_rules(), None);
        assert_eq!(plain.with_flag_rules(rules).flag_rules(), Some(rules));
    }
}
