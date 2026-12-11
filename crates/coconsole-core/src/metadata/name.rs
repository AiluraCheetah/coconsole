//! Command naming and spelling validation.

use super::CommandMetadata;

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
    /// The name as declared by the author.
    declared_name: CommandName<'a>,
    /// The canonical effective name used for matching.
    effective_name: CommandName<'a>,
    /// Optional aliases that also match this command.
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

#[cfg(test)]
mod tests {
    use super::super::{
        CommandIdentity, CommandMetadata, CommandName, validate_command_identities,
        validate_command_spellings,
    };
    use crate::test_support::SCHEMA_V1;

    #[test]
    fn cli_token_classification_covers_empty_dash_and_whitespace() {
        for (value, expected) in [
            ("build", true),
            ("a-b", true),
            ("v1", true),
            ("", false),
            ("-", false),
            ("-x", false),
            ("--long", false),
            ("a b", false),
            ("a\tb", false),
            ("a\u{7}b", false),
            (" leading", false),
        ] {
            assert_eq!(
                CommandName::new(value).is_cli_token(),
                expected,
                "{value:?}"
            );
        }
    }

    #[test]
    fn identity_matches_effective_name_and_aliases_only() {
        let aliases = [CommandName::new("ship"), CommandName::new("release")];
        let identity = CommandIdentity::new(
            CommandName::new("deploy-project"),
            CommandName::new("deploy"),
            &aliases,
        );

        assert!(identity.matches("deploy"));
        assert!(identity.matches("ship"));
        assert!(identity.matches("release"));
        assert!(!identity.matches("deploy-project"));
        assert!(!identity.matches("shipx"));
        assert!(!identity.matches(""));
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
