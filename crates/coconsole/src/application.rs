//! Standalone declarative composition, without parsing or execution.

use coconsole_core::ApplicationIdentity;

use crate::commands::{CommandDescriptor, RegistrationError, validate_inputs};

/// Starts composition for a single-command application.
pub struct Application {
    identity: ApplicationIdentity,
}

impl Application {
    /// Set the invocation name used by the standalone application.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            identity: ApplicationIdentity::new(name),
        }
    }

    /// Select one `#[command]` companion as the root, without a subcommand.
    ///
    /// This consumes the draft and validates the command's effective inputs
    /// without parsing any arguments or invoking the handler.
    ///
    /// A raw handler cannot replace the generated declaration:
    ///
    /// ```compile_fail,E0308
    /// use coconsole::Application;
    ///
    /// fn plain() {}
    /// let _ = Application::new("plain").root(plain);
    /// ```
    pub fn root<D>(
        self,
        descriptor: CommandDescriptor<D>,
    ) -> Result<RootApplication<D>, RegistrationError> {
        validate_inputs(&descriptor.metadata())?;
        Ok(RootApplication {
            identity: self.identity,
            descriptor,
        })
    }
}

/// A validated standalone root, separate from hierarchical composition.
///
/// There is no operation that adds a subcommand or a second root:
///
/// ```compile_fail,E0599
/// use coconsole::{Application, command};
///
/// #[command]
/// fn greet() {}
///
/// let root = Application::new("greet").root(greet::COMMAND).unwrap();
/// let _ = root.root(greet::COMMAND);
/// ```
pub struct RootApplication<D> {
    identity: ApplicationIdentity,
    descriptor: CommandDescriptor<D>,
}

impl<D> RootApplication<D> {
    /// Name of the executable invocation, independent of the Rust handler name.
    pub fn name(&self) -> &str {
        self.identity.name()
    }
}

/// Technical read access for the parser-neutral integration fixture.
/// Not a standalone runner or a supported handwritten adapter contract.
#[doc(hidden)]
pub fn root_descriptor<D>(application: &RootApplication<D>) -> &CommandDescriptor<D> {
    &application.descriptor
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::__internal::{
        CommandIdentity, CommandMetadata, CommandName, InputKind, PublicInput, SchemaVersion,
        Validation, generated_command,
    };

    #[test]
    fn rejects_bad_root_metadata_before_binding() {
        // Malformed technical descriptor: repeated positionals cannot be published.
        const NAME: CommandName<'static> = CommandName::new("value");
        const INPUT: PublicInput<'static> =
            PublicInput::new(NAME, InputKind::Positional, Validation::None);
        const INPUTS: &[PublicInput<'static>] = &[INPUT, INPUT];
        let descriptor = generated_command(
            (),
            |_| {
                let name = CommandName::new("calculate");
                CommandMetadata::new(
                    CommandIdentity::new(name, name, &[]),
                    SchemaVersion::new(1),
                    INPUTS,
                )
            },
            None,
        );
        assert!(matches!(
            Application::new("sum").root(descriptor),
            Err(RegistrationError::DuplicateInput {
                command: "calculate",
                input: "value"
            })
        ));
    }
}
