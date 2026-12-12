//! Explicit command registration: the collecting `Commands` builder
//! and the validated `CommandSet` scope it publishes.

use crate::core_contracts::metadata::{
    CommandIdentity, CommandMetadata, CommandName, PublicInput, first_inherited_input_collision,
};

use super::RegistrationError;
use super::descriptor::{CommandDescriptor, validate_command};
use super::globals::project_global_options;
use crate::execution::{AsyncAdapter, GlobalFlags, SyncAdapter};

/// Collects command declarations explicitly during application composition.
pub struct Commands {
    pub(crate) scope: CommandSet,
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

/// Declared application globals for one scope: absent, one group, or a
/// duplicate group (rejected when the set is published).
#[derive(Debug, Default)]
pub(crate) enum DeclaredGlobals {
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
    pub(crate) fn empty() -> Self {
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
    /// every sibling spelling at composition. The aliases are owned by
    /// the resulting command set and freed with it.
    pub fn group_with_aliases(
        &mut self,
        name: &'static str,
        aliases: &'static [&'static str],
        register: impl FnOnce(&mut Self),
    ) {
        let mut children = Self::empty();
        register(&mut children);
        let name = CommandName::new(name);
        let aliases: Vec<CommandName<'static>> = aliases
            .iter()
            .map(|alias| CommandName::new(alias))
            .collect();
        self.scope.entries.push(Entry::Group {
            identity: CommandIdentity::new(name, name, &[]),
            aliases,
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

/// One immediate entry of a command scope: a leaf command or a named
/// group with its own child scope.
#[derive(Debug)]
pub(crate) enum Entry {
    Command(RegisteredCommand),
    Group {
        identity: CommandIdentity<'static>,
        /// Group aliases owned by this entry, freed with the command set.
        /// The identity carries no aliases slice; consumers read these.
        aliases: Vec<CommandName<'static>>,
        children: CommandSet,
    },
}

/// A validated leaf command: canonical metadata plus its erased
/// sync/async adapters.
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

    pub(crate) fn aliases(&self) -> &[CommandName<'static>] {
        match self {
            Self::Command(command) => command.metadata.identity().aliases(),
            Self::Group { aliases, .. } => aliases,
        }
    }
}

/// A validated scope of commands and groups in explicit registration order.
#[derive(Debug)]
pub struct CommandSet {
    pub(crate) entries: Vec<Entry>,
    pub(crate) globals: DeclaredGlobals,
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
            let Entry::Group {
                identity, children, ..
            } = scope.find(parent.as_ref())?
            else {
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
        self.entries.iter().find(|entry| {
            entry.identity().effective_name().as_str() == spelling
                || entry
                    .aliases()
                    .iter()
                    .any(|alias| alias.as_str() == spelling)
        })
    }

    pub(crate) fn validate(&self, root: bool) -> Result<(), RegistrationError> {
        match self.globals {
            DeclaredGlobals::Duplicate => return Err(RegistrationError::DuplicateGlobalGroup),
            DeclaredGlobals::One(_) if !root => return Err(RegistrationError::NestedGlobalGroup),
            _ => {}
        }

        // Spelling collisions over each entry's effective name and
        // aliases (group aliases live on the entry, not the identity),
        // replicating `validate_command_identities` reporting: entries
        // in order, spellings in declaration order, a within-entry
        // repeat reported before an earlier-entry match.
        for (index, entry) in self.entries.iter().enumerate() {
            let declared = entry.identity().declared_name();
            let spellings = core::iter::once(entry.identity().effective_name())
                .chain(entry.aliases().iter().copied());
            let mut seen: Vec<CommandName<'static>> = Vec::new();
            for spelling in spellings {
                let earlier = if seen.contains(&spelling) {
                    Some(declared)
                } else {
                    self.entries[..index]
                        .iter()
                        .find(|earlier| {
                            earlier.identity().effective_name() == spelling
                                || earlier.aliases().contains(&spelling)
                        })
                        .map(|earlier| earlier.identity().declared_name())
                };
                if let Some(first) = earlier {
                    return Err(RegistrationError::DuplicateSpelling {
                        spelling: spelling.as_str(),
                        first: first.as_str(),
                        second: declared.as_str(),
                    });
                }
                seen.push(spelling);
            }
        }
        for entry in &self.entries {
            let name = entry.identity().effective_name().as_str();
            match entry {
                Entry::Command(command) => validate_command(&command.metadata)?,
                Entry::Group {
                    identity: _,
                    aliases,
                    children,
                } => {
                    if !CommandName::new(name).is_cli_token() {
                        return Err(RegistrationError::InvalidGroupName { name });
                    }
                    for alias in aliases {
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

    pub(crate) fn validate_inherited(
        &self,
        globals: &[PublicInput<'_>],
    ) -> Result<(), RegistrationError> {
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
                Entry::Group {
                    identity, children, ..
                } => children.validate_inherited(globals).map_err(|source| {
                    RegistrationError::InGroup {
                        group: identity.effective_name().as_str(),
                        source: Box::new(source),
                    }
                })?,
            }
        }
        Ok(())
    }
}
