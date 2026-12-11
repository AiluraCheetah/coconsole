//! Parser-facing projection of declared global options onto scopes.

use crate::core_contracts::metadata::{InputKind, PublicInput, first_input_collision};

use super::RegistrationError;
use super::set::CommandSet;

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
