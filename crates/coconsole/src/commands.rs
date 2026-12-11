//! Explicit command registration, separate from terminal I/O and execution.

use core::fmt;

use crate::execution::{AsyncAdapter, GlobalFlags, SyncAdapter};

use coconsole_core::metadata::{
    CommandIdentity, CommandMetadata, CommandName, InputKind, PublicInput,
    first_inherited_input_collision, first_input_collision, validate_command_identities,
};

/// Opaque companion emitted by the command attribute.
///
/// Its fields are not available to consumer code.
///
/// ```compile_fail,E0451
/// use coconsole::__internal::{CommandDescriptor, CommandMetadata};
///
/// fn read(_: &()) -> CommandMetadata<'static> { unreachable!() }
/// let _ = CommandDescriptor { declaration: (), read_metadata: read, adapter: None };
/// ```
#[doc(hidden)]
pub struct CommandDescriptor<D> {
    declaration: D,
    read_metadata: fn(&D) -> CommandMetadata<'static>,
    adapter: Option<SyncAdapter>,
    async_adapter: Option<AsyncAdapter>,
    registration_name: Option<CommandName<'static>>,
    /// Per-registration machine-mode refusal from the named-reuse form
    /// (`#[command(machine = false)]` on the registration struct);
    /// `None` keeps the reused handler's own declaration unchanged.
    registration_machine_disabled: Option<bool>,
}

impl<D> CommandDescriptor<D> {
    pub(crate) fn sync_adapter(&self) -> Option<SyncAdapter> {
        self.adapter
    }

    pub(crate) fn async_adapter(&self) -> Option<AsyncAdapter> {
        self.async_adapter
    }

    pub(crate) fn metadata(&self) -> CommandMetadata<'static> {
        let metadata = (self.read_metadata)(&self.declaration).resolve_names(
            None,
            self.registration_name,
            None,
        );
        match self.registration_machine_disabled {
            Some(disabled) => metadata.with_machine_disabled(disabled),
            None => metadata,
        }
    }
}

pub(crate) fn validate_inputs(
    metadata: &CommandMetadata<'static>,
) -> Result<(), RegistrationError> {
    if let Some(collision) = first_input_collision(metadata.inputs()) {
        return Err(RegistrationError::DuplicateInput {
            command: metadata.identity().effective_name().as_str(),
            input: collision.name(),
        });
    }
    Ok(())
}

/// Validates one declaration's spellings and inputs, without scope context.
///
/// This is the per-command part of [`CommandSet::validate`], shared with the
/// standalone root path so a generated declaration is held to the same rules
/// whether it is registered in a tree or selected as the root.
pub(crate) fn validate_command(
    metadata: &CommandMetadata<'static>,
) -> Result<(), RegistrationError> {
    let identity = metadata.identity();
    for spelling in
        core::iter::once(identity.effective_name()).chain(identity.aliases().iter().copied())
    {
        if !spelling.is_cli_token() {
            return Err(RegistrationError::InvalidCommandSpelling {
                command: identity.declared_name().as_str(),
                spelling: spelling.as_str(),
            });
        }
    }
    validate_inputs(metadata)
}

/// Validates a single declaration selected as the standalone root.
///
/// Mirrors the scope checks of [`CommandSet::validate`] for a one-command
/// scope: spellings within the declaration must not collide, every spelling
/// must be a CLI token, and inputs must not conflict.
pub(crate) fn validate_single_command(
    metadata: &CommandMetadata<'static>,
) -> Result<(), RegistrationError> {
    validate_command_identities(core::iter::once(metadata.identity())).map_err(|collision| {
        RegistrationError::DuplicateSpelling {
            spelling: collision.spelling.as_str(),
            first: collision.first.as_str(),
            second: collision.second.as_str(),
        }
    })?;
    validate_command(metadata)
}

impl<D> core::ops::Deref for CommandDescriptor<D> {
    type Target = D;

    fn deref(&self) -> &D {
        &self.declaration
    }
}

/// Constructor for macro expansions; not a supported manual registration API.
#[doc(hidden)]
pub const fn generated_command<D>(
    declaration: D,
    read_metadata: fn(&D) -> CommandMetadata<'static>,
    adapter: Option<SyncAdapter>,
    async_adapter: Option<AsyncAdapter>,
) -> CommandDescriptor<D> {
    CommandDescriptor {
        declaration,
        read_metadata,
        adapter,
        async_adapter,
        registration_name: None,
        registration_machine_disabled: None,
    }
}

/// Applies a naming declaration emitted for composition, not a manual API.
///
/// `machine_disabled` carries the registration's own
/// `#[command(machine = false)]` choice (`Some(true)` when declared,
/// `None` when absent, leaving the reused handler's declaration
/// unchanged for this registration).
#[doc(hidden)]
pub const fn generated_registration<D>(
    mut descriptor: CommandDescriptor<D>,
    name: &'static str,
    machine_disabled: Option<bool>,
) -> CommandDescriptor<D> {
    descriptor.registration_name = Some(CommandName::new(name));
    descriptor.registration_machine_disabled = machine_disabled;
    descriptor
}

/// Collects command declarations explicitly during application composition.
pub struct Commands {
    scope: CommandSet,
}

impl crate::compose::Composable for Commands {
    type Output = CommandSet;
    type Error = RegistrationError;

    fn empty() -> Self {
        Self::empty()
    }

    fn validate(&self) -> Result<(), RegistrationError> {
        self.scope.validate(true)?;
        if let Some(flags) = self.scope.global_flags() {
            project_global_options(&self.scope, flags.inputs)?;
        }
        Ok(())
    }

    fn into_output(self) -> CommandSet {
        self.scope
    }
}

#[derive(Debug, Default)]
enum DeclaredGlobals {
    #[default]
    Absent,
    One(GlobalFlags),
    Duplicate,
}

/// Installs the global group emitted by the root console annotation.
#[doc(hidden)]
pub fn declare_console_globals(commands: &mut Commands, flags: GlobalFlags) {
    commands.scope.globals = match commands.scope.globals {
        DeclaredGlobals::Absent => DeclaredGlobals::One(flags),
        _ => DeclaredGlobals::Duplicate,
    };
}

impl Commands {
    fn empty() -> Self {
        Self {
            scope: CommandSet {
                entries: Vec::new(),
                globals: DeclaredGlobals::Absent,
            },
        }
    }

    /// Runs an explicit registration function and publishes only a valid tree.
    #[doc(hidden)]
    pub fn compose(register: impl FnOnce(&mut Self)) -> Result<CommandSet, RegistrationError> {
        crate::compose::compose_registry(register)
    }

    /// Composes a named group using an ordinary registration function.
    ///
    /// The name is one CLI token, not an option or a path. The group's children
    /// share a scope distinct from their parent's scope.
    pub fn group(&mut self, name: &'static str, register: impl FnOnce(&mut Self)) {
        self.group_with_aliases(name, &[], register);
    }

    /// Composes a named group that also answers to explicit aliases.
    ///
    /// Aliases are single CLI tokens in the parent scope, validated against
    /// every sibling spelling at composition. Registration is process-lifetime
    /// composition, so the aliases are retained for the resulting command set.
    pub fn group_with_aliases(
        &mut self,
        name: &'static str,
        aliases: &'static [&'static str],
        register: impl FnOnce(&mut Self),
    ) {
        let mut children = Self::empty();
        register(&mut children);
        let name = CommandName::new(name);
        let aliases: &'static [CommandName<'static>] = if aliases.is_empty() {
            &[]
        } else {
            Box::leak(
                aliases
                    .iter()
                    .map(|alias| CommandName::new(alias))
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
            )
        };
        self.scope.entries.push(Entry::Group {
            identity: CommandIdentity::new(name, name, aliases),
            children: children.scope,
        });
    }

    /// Includes the companion declaration emitted by `#[command]`.
    ///
    /// An ordinary function is not a registration descriptor:
    ///
    /// ```compile_fail
    /// use coconsole::Commands;
    ///
    /// fn raw_handler() {}
    /// let _ = Commands::compose(|commands| commands.register(raw_handler));
    /// ```
    ///
    /// A handwritten provider with the same metadata method is not a descriptor:
    ///
    /// ```compile_fail,E0308
    /// use coconsole::{Commands, __internal::CommandMetadata};
    ///
    /// struct Handwritten;
    /// impl Handwritten {
    ///     fn __metadata(&self) -> CommandMetadata<'static> { unreachable!() }
    /// }
    /// let _ = Commands::compose(|commands| commands.register(Handwritten));
    /// ```
    #[doc(hidden)]
    pub fn register<D>(&mut self, descriptor: CommandDescriptor<D>) {
        let metadata = descriptor.metadata();
        self.scope.entries.push(Entry::Command(RegisteredCommand {
            metadata,
            adapter: descriptor.sync_adapter(),
            async_adapter: descriptor.async_adapter(),
        }));
    }
}

#[derive(Debug)]
pub(crate) enum Entry {
    Command(RegisteredCommand),
    Group {
        identity: CommandIdentity<'static>,
        children: CommandSet,
    },
}

#[derive(Debug)]
pub(crate) struct RegisteredCommand {
    pub(crate) metadata: CommandMetadata<'static>,
    pub(crate) adapter: Option<SyncAdapter>,
    pub(crate) async_adapter: Option<AsyncAdapter>,
}

impl Entry {
    pub(crate) fn identity(&self) -> &CommandIdentity<'static> {
        match self {
            Self::Command(command) => command.metadata.identity(),
            Self::Group { identity, .. } => identity,
        }
    }
}

/// A validated scope of commands and groups in explicit registration order.
#[derive(Debug)]
pub struct CommandSet {
    pub(crate) entries: Vec<Entry>,
    globals: DeclaredGlobals,
}

impl CommandSet {
    pub(crate) fn global_flags(&self) -> Option<&GlobalFlags> {
        match &self.globals {
            DeclaredGlobals::One(flags) => Some(flags),
            _ => None,
        }
    }

    /// Canonical names of immediate commands and groups, in registration order.
    pub fn names(&self) -> impl Iterator<Item = &str> + '_ {
        self.entries
            .iter()
            .map(|entry| entry.identity().effective_name().as_str())
    }

    /// Matches an immediate command or group and returns its canonical name.
    pub fn resolve(&self, spelling: &str) -> Option<&str> {
        self.find(spelling)
            .map(|entry| entry.identity().effective_name().as_str())
    }

    /// Finds the validated child scope of an immediate group.
    pub fn subcommands(&self, spelling: &str) -> Option<&Self> {
        match self.find(spelling)? {
            Entry::Group { children, .. } => Some(children),
            Entry::Command(_) => None,
        }
    }

    /// Resolves a complete route to a command and returns its canonical segments.
    ///
    /// The input contains command/group spellings only, not arguments or flags.
    /// Missing segments, group-only paths, and extra segments after a command
    /// do not select a command.
    pub fn resolve_path(&self, path: &[&str]) -> Option<Vec<&str>> {
        let mut canonical = Vec::with_capacity(path.len());
        let metadata = self.leaf(path, |group| canonical.push(group))?;
        canonical.push(metadata.metadata.identity().effective_name().as_str());
        Some(canonical)
    }

    pub(crate) fn leaf(
        &self,
        path: &[impl AsRef<str>],
        mut group: impl FnMut(&'static str),
    ) -> Option<&RegisteredCommand> {
        let (leaf, parents) = path.split_last()?;
        let mut scope = self;
        for parent in parents {
            let Entry::Group { identity, children } = scope.find(parent.as_ref())? else {
                return None;
            };
            group(identity.effective_name().as_str());
            scope = children;
        }
        match scope.find(leaf.as_ref())? {
            Entry::Command(metadata) => Some(metadata),
            Entry::Group { .. } => None,
        }
    }

    fn find(&self, spelling: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| entry.identity().matches(spelling))
    }

    fn validate(&self, root: bool) -> Result<(), RegistrationError> {
        match self.globals {
            DeclaredGlobals::Duplicate => return Err(RegistrationError::DuplicateGlobalGroup),
            DeclaredGlobals::One(_) if !root => return Err(RegistrationError::NestedGlobalGroup),
            _ => {}
        }

        validate_command_identities(self.entries.iter().map(Entry::identity)).map_err(
            |collision| RegistrationError::DuplicateSpelling {
                spelling: collision.spelling.as_str(),
                first: collision.first.as_str(),
                second: collision.second.as_str(),
            },
        )?;
        for entry in &self.entries {
            let name = entry.identity().effective_name().as_str();
            match entry {
                Entry::Command(command) => validate_command(&command.metadata)?,
                Entry::Group { identity, children } => {
                    if !CommandName::new(name).is_cli_token() {
                        return Err(RegistrationError::InvalidGroupName { name });
                    }
                    for alias in identity.aliases() {
                        if !alias.is_cli_token() {
                            return Err(RegistrationError::InvalidGroupName {
                                name: alias.as_str(),
                            });
                        }
                    }
                    children
                        .validate(false)
                        .map_err(|source| RegistrationError::InGroup {
                            group: name,
                            source: Box::new(source),
                        })?;
                }
            }
        }
        Ok(())
    }

    fn validate_inherited(&self, globals: &[PublicInput<'_>]) -> Result<(), RegistrationError> {
        for entry in &self.entries {
            match entry {
                Entry::Command(command) => {
                    let metadata = &command.metadata;
                    if let Some(collision) =
                        first_inherited_input_collision(metadata.inputs(), globals)
                    {
                        return Err(RegistrationError::GlobalOptionCollision {
                            command: Some(metadata.identity().effective_name().as_str()),
                            input: collision.name().to_owned(),
                        });
                    }
                }
                Entry::Group { identity, children } => children
                    .validate_inherited(globals)
                    .map_err(|source| RegistrationError::InGroup {
                        group: identity.effective_name().as_str(),
                        source: Box::new(source),
                    })?,
            }
        }
        Ok(())
    }
}

/// Parser-facing view of validated global and local metadata, not a declaration API.
#[doc(hidden)]
pub struct ProjectedOptions<'a> {
    commands: &'a CommandSet,
    globals: &'a [PublicInput<'a>],
}

impl<'a> ProjectedOptions<'a> {
    /// Options visible before selecting a subcommand.
    pub fn globals(&self) -> &'a [PublicInput<'a>] {
        self.globals
    }

    /// Effective leaf inputs: inherited options followed by local declarations.
    pub fn for_path(&self, path: &[&str]) -> Option<impl Iterator<Item = &'a PublicInput<'a>>> {
        let local = self.commands.leaf(path, |_| {})?.metadata.inputs();
        Some(self.globals.iter().chain(local))
    }
}

/// Validates a parser-side projection of already-declared named options.
/// Does not register options or choose a public declaration syntax.
#[doc(hidden)]
pub fn project_global_options<'a>(
    commands: &'a CommandSet,
    globals: &'a [PublicInput<'a>],
) -> Result<ProjectedOptions<'a>, RegistrationError> {
    if let Some(input) = globals
        .iter()
        .find(|input| !matches!(input.kind(), InputKind::Flag { .. }))
    {
        return Err(RegistrationError::GlobalOptionNotNamed {
            input: input.name().as_str().to_owned(),
        });
    }
    if let Some(collision) = first_input_collision(globals) {
        return Err(RegistrationError::GlobalOptionCollision {
            command: None,
            input: collision.name().to_owned(),
        });
    }
    commands.validate_inherited(globals)?;
    Ok(ProjectedOptions { commands, globals })
}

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
    use super::*;
    use coconsole_core::metadata::{
        CommandIdentity, CommandName, InputKind, PublicInput, SchemaVersion, Validation,
    };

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
