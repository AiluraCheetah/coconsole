//! Explicit command registration, separate from terminal I/O and execution.

use core::fmt;

use coconsole_core::metadata::{
    CommandMetadata, first_input_collision, validate_command_spellings,
};

/// Opaque companion emitted by the command attribute.
///
/// Its fields are not available to consumer code.
///
/// ```compile_fail,E0451
/// use coconsole::__internal::{CommandDescriptor, CommandMetadata};
///
/// fn read(_: &()) -> CommandMetadata<'static> { unreachable!() }
/// let _ = CommandDescriptor { declaration: (), read_metadata: read };
/// ```
#[doc(hidden)]
pub struct CommandDescriptor<D> {
    declaration: D,
    read_metadata: fn(&D) -> CommandMetadata<'static>,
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
) -> CommandDescriptor<D> {
    CommandDescriptor {
        declaration,
        read_metadata,
    }
}

/// Collects command declarations explicitly during application composition.
pub struct Commands {
    declarations: Vec<CommandMetadata<'static>>,
}

impl Commands {
    /// Run an explicit registration function and publish only a valid set.
    pub fn compose(register: impl FnOnce(&mut Self)) -> Result<CommandSet, RegistrationError> {
        let mut commands = Self {
            declarations: Vec::new(),
        };
        register(&mut commands);

        validate_command_spellings(&commands.declarations).map_err(|collision| {
            RegistrationError::DuplicateSpelling {
                spelling: collision.spelling.as_str(),
                first: collision.first.as_str(),
                second: collision.second.as_str(),
            }
        })?;
        for metadata in &commands.declarations {
            let command = metadata.identity().effective_name().as_str();
            if let Some(collision) = first_input_collision(metadata.inputs()) {
                return Err(RegistrationError::DuplicateInput {
                    command,
                    input: collision.name(),
                });
            }
        }
        Ok(CommandSet {
            declarations: commands.declarations,
        })
    }

    /// Include the companion declaration emitted by `#[command]`.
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
    pub fn register<D>(&mut self, descriptor: CommandDescriptor<D>) {
        self.declarations
            .push((descriptor.read_metadata)(&descriptor.declaration));
    }
}

/// A validated command set in explicit registration order.
#[derive(Debug)]
pub struct CommandSet {
    declarations: Vec<CommandMetadata<'static>>,
}

impl CommandSet {
    /// Canonical names in registration order, without expanding aliases.
    pub fn names(&self) -> impl Iterator<Item = &str> + '_ {
        self.declarations
            .iter()
            .map(|command| command.identity().effective_name().as_str())
    }

    /// Match a canonical spelling or explicit alias and return its canonical name.
    pub fn resolve(&self, spelling: &str) -> Option<&str> {
        self.declarations
            .iter()
            .map(CommandMetadata::identity)
            .find(|identity| identity.matches(spelling))
            .map(|identity| identity.effective_name().as_str())
    }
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
    /// Input names, aliases or short spellings collided within one command.
    DuplicateInput {
        /// Canonical name of the affected command.
        command: &'static str,
        /// The disputed spelling or the input that introduced it.
        input: &'static str,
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
            Self::DuplicateInput { command, input } => write!(
                f,
                "command '{command}' has conflicting CLI input metadata at '{input}'",
            ),
        }
    }
}

impl std::error::Error for RegistrationError {}

#[cfg(test)]
mod tests {
    use super::*;
    use coconsole_core::metadata::{
        CommandIdentity, CommandName, InputKind, PublicInput, SchemaVersion, Validation,
    };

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
        let error = Commands::compose(|commands| commands.declarations.push(BAD)).unwrap_err();
        assert_eq!(
            error,
            RegistrationError::DuplicateInput {
                command: "build",
                input: "target"
            }
        );
    }
}
