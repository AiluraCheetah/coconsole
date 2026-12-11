//! Command naming and spelling validation.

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

    pub(crate) fn spellings(&self) -> impl Iterator<Item = CommandName<'a>> + '_ {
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
}
