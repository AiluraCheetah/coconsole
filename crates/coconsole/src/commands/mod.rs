//! Explicit command registration, separate from terminal I/O and execution.
//!
//! Split by responsibility: `descriptor` (macro-emitted companions and
//! their validation), `set` (the collecting builder and validated
//! scope), `globals` (parser-facing global-option projection),
//! `command_output` (the `CommandOutput` return contract), and
//! `RegistrationError` below.

pub(crate) mod command_output;

mod descriptor;
mod globals;
mod set;

pub use descriptor::{CommandDescriptor, generated_command, generated_registration};
pub use globals::{ProjectedOptions, project_global_options};
pub use set::{CommandSet, Commands, declare_console_globals};

pub(crate) use descriptor::validate_single_command;
pub(crate) use set::Entry;

use core::fmt;

/// Invalid effective metadata prevented the command set from being published.
#[derive(Debug, PartialEq, Eq)]
pub enum RegistrationError {
    /// Two declarations claimed the same command name or alias.
    DuplicateSpelling {
        /// The disputed CLI spelling.
        spelling: &'static str,
        /// The first declaration's Rust name.
        first: &'static str,
        /// The later declaration's Rust name.
        second: &'static str,
    },
    /// A command name or alias was not a single non-option token.
    InvalidCommandSpelling {
        /// The Rust declaration name.
        command: &'static str,
        /// The invalid effective name or alias.
        spelling: &'static str,
    },
    /// A group name was not a single non-option token.
    InvalidGroupName {
        /// The invalid group name.
        name: &'static str,
    },
    /// A child scope contained invalid metadata.
    InGroup {
        /// The canonical group containing the error.
        group: &'static str,
        /// The error in that group's scope.
        source: Box<RegistrationError>,
    },
    /// A second application-wide flag group was supplied.
    DuplicateGlobalGroup,
    /// A global declaration was placed in a child group.
    NestedGlobalGroup,
    /// Only named options can be projected into all scopes.
    GlobalOptionNotNamed {
        /// The non-option declaration name.
        input: String,
    },
    /// A global option overlaps another global or a local declaration.
    GlobalOptionCollision {
        /// Canonical leaf name for a local conflict, absent for global/global conflicts.
        command: Option<&'static str>,
        /// Spelling or declaration introducing the collision.
        input: String,
    },
    /// Input names, aliases or short spellings collided within one command.
    DuplicateInput {
        /// Canonical name of the affected command.
        command: &'static str,
        /// The disputed spelling or the input that introduced it.
        input: &'static str,
    },
    /// The application invocation name was not a single non-option token.
    InvalidApplicationName {
        /// The rejected application name supplied at the composition root.
        name: String,
    },
}

impl fmt::Display for RegistrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateSpelling {
                spelling,
                first,
                second,
            } => write!(
                f,
                "command spelling '{spelling}' is shared by '{first}' and '{second}'",
            ),
            Self::InvalidCommandSpelling { command, spelling } => {
                write!(
                    f,
                    "invalid CLI spelling {spelling:?} for command '{command}'"
                )
            }
            Self::InvalidGroupName { name } => write!(f, "invalid command group name {name:?}"),
            Self::InGroup { group, source } => write!(f, "group '{group}': {source}"),
            Self::DuplicateGlobalGroup => {
                f.write_str("an application can declare only one global flag group")
            }
            Self::NestedGlobalGroup => {
                f.write_str("declare global flags on the root console registration")
            }
            Self::GlobalOptionNotNamed { input } => {
                write!(f, "global input '{input}' is not a named option")
            }
            Self::GlobalOptionCollision {
                command: Some(command),
                input,
            } => {
                write!(
                    f,
                    "command '{command}' input '{input}' conflicts with a global option"
                )
            }
            Self::GlobalOptionCollision {
                command: None,
                input,
            } => {
                write!(f, "duplicate global option spelling at '{input}'")
            }
            Self::DuplicateInput { command, input } => write!(
                f,
                "command '{command}' has conflicting CLI input metadata at '{input}'",
            ),
            Self::InvalidApplicationName { name } => write!(
                f,
                "invalid application name {name:?}: expected a single non-option token"
            ),
        }
    }
}

impl std::error::Error for RegistrationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InGroup { source, .. } => Some(source.as_ref()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::set::{DeclaredGlobals, RegisteredCommand};
    use super::*;
    use crate::core_contracts::metadata::CommandMetadata;
    use crate::core_contracts::metadata::{
        CommandIdentity, CommandName, InputKind, PublicInput, SchemaVersion, Validation,
    };

    use crate::execution::GlobalFlags;

    fn register_aliased(commands: &mut Commands) {
        // Technical metadata fixture: public alias declaration syntax is separate.
        commands.register(generated_command(
            (),
            |_| {
                const ALIASES: &[CommandName<'static>] = &[CommandName::new("b")];
                CommandMetadata::new(
                    CommandIdentity::new(
                        CommandName::new("build"),
                        CommandName::new("build"),
                        ALIASES,
                    ),
                    SchemaVersion::new(1),
                    &[],
                )
            },
            None,
            None,
        ));
    }

    #[test]
    fn aliases_are_local_and_resolve_to_canonical_ancestry() {
        // The alias can be reused in separate scopes, but does not appear in help names.
        let scope = Commands::compose(|commands| {
            commands.group("project", register_aliased);
            commands.group("ci", register_aliased);
        })
        .unwrap();
        assert_eq!(
            scope.resolve_path(&["project", "b"]),
            Some(vec!["project", "build"])
        );
        assert_eq!(scope.resolve_path(&["ci", "b"]), Some(vec!["ci", "build"]));
        assert!(scope.resolve_path(&["b"]).is_none());
        assert_eq!(
            scope
                .subcommands("project")
                .unwrap()
                .names()
                .collect::<Vec<_>>(),
            ["build"]
        );
    }

    #[test]
    fn a_command_alias_participates_in_the_same_scope_as_group_names() {
        // Test both registration orders: neither type of node wins a collision.
        for group_first in [false, true] {
            let error = Commands::compose(|commands| {
                if group_first {
                    commands.group("b", |_| {});
                    register_aliased(commands);
                } else {
                    register_aliased(commands);
                    commands.group("b", |_| {});
                }
            })
            .unwrap_err();
            assert_eq!(
                error,
                RegistrationError::DuplicateSpelling {
                    spelling: "b",
                    first: if group_first { "b" } else { "build" },
                    second: if group_first { "build" } else { "b" },
                }
            );
        }
    }

    #[test]
    fn invalid_input_metadata_prevents_composition() {
        // Exercise the internal guard with malformed metadata without making
        // raw metadata a supported registration surface.
        const INPUT: PublicInput<'static> = PublicInput::new(
            CommandName::new("target"),
            InputKind::Positional,
            Validation::None,
        );
        const INPUTS: &[PublicInput<'static>] = &[INPUT, INPUT];
        const BAD: CommandMetadata<'static> = CommandMetadata::new(
            CommandIdentity::new(CommandName::new("build"), CommandName::new("build"), &[]),
            SchemaVersion::new(1),
            INPUTS,
        );
        let error = Commands::compose(|commands| {
            commands
                .scope
                .entries
                .push(Entry::Command(RegisteredCommand {
                    metadata: BAD,
                    adapter: None,
                    async_adapter: None,
                }))
        })
        .unwrap_err();
        assert_eq!(
            error,
            RegistrationError::DuplicateInput {
                command: "build",
                input: "target"
            }
        );
    }

    #[test]
    fn declared_globals_install_once_and_validate_duplicates_and_nesting() {
        fn flags() -> GlobalFlags {
            crate::execution::generated_globals(&[], |_| Ok(Box::new(())))
        }

        let mut commands = Commands::empty();
        assert!(commands.scope.global_flags().is_none());
        declare_console_globals(&mut commands, flags());
        let installed = commands
            .scope
            .global_flags()
            .expect("one declared global group");
        assert!(installed.inputs.is_empty());
        assert!(commands.scope.validate(true).is_ok());

        declare_console_globals(&mut commands, flags());
        assert_eq!(
            commands.scope.validate(true),
            Err(RegistrationError::DuplicateGlobalGroup)
        );

        let nested = CommandSet {
            entries: Vec::new(),
            globals: DeclaredGlobals::One(flags()),
        };
        assert_eq!(
            nested.validate(false),
            Err(RegistrationError::NestedGlobalGroup)
        );
    }

    #[test]
    fn registration_error_source_only_exists_for_group_errors() {
        use std::error::Error as _;

        let grouped = RegistrationError::InGroup {
            group: "project",
            source: Box::new(RegistrationError::DuplicateGlobalGroup),
        };
        let source = grouped.source().expect("grouped error source");
        assert_eq!(
            format!("{source}"),
            format!("{}", RegistrationError::DuplicateGlobalGroup)
        );

        assert!(RegistrationError::DuplicateGlobalGroup.source().is_none());
    }
}
