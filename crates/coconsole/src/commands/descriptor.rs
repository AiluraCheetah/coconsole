//! Opaque companions emitted by the command attribute and their
//! validation against declared metadata.

use crate::core_contracts::metadata::{
    CommandMetadata, CommandName, first_input_collision, validate_command_identities,
};

use super::RegistrationError;
use crate::execution::{AsyncAdapter, SyncAdapter};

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

/// Reject declared inputs whose names, aliases, or short flags collide.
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
