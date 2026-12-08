//! Declarative application composition and the minimal synchronous entry point.

use std::process::ExitCode;

use coconsole_container::FrozenServices;
use coconsole_core::ApplicationIdentity;

use crate::{
    CommandSet,
    commands::{CommandDescriptor, RegistrationError, validate_inputs},
    execution::{execute_application, execute_root},
    text_output::write_process_result,
};

/// Starts composing a declarative root or explicitly registered command tree.
pub struct Application {
    identity: ApplicationIdentity,
    version: Option<String>,
    services: Option<FrozenServices>,
}

impl Application {
    /// Set the invocation name used by the standalone application.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            identity: ApplicationIdentity::new(name),
            version: None,
            services: None,
        }
    }

    /// Supply the frozen registry unannotated handler parameters resolve from.
    ///
    /// Declaration does not change: command, CLI-argument, and global
    /// metadata stay in `#[command]` signatures, and an unannotated parameter
    /// names its service. Only the selected synchronous handler's parameters
    /// resolve, after CLI binding and before the handler runs; help, version,
    /// and parser or input-binding errors construct nothing. An
    /// `invalid_usage` error returned by the handler itself occurs after
    /// construction. Asynchronous handlers are not executed by the minimal
    /// sync executor.
    pub fn services(mut self, services: FrozenServices) -> Self {
        self.services = Some(services);
        self
    }

    /// Enable the built-in root version display with this application version.
    pub fn version(mut self, version: impl Into<String>) -> Self {
        self.version = Some(version.into());
        self
    }

    /// Select the command tree validated by `Commands::compose`.
    pub fn commands(self, commands: CommandSet) -> CommandApplication {
        CommandApplication {
            application: self,
            commands,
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
            application: self,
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
    application: Application,
    descriptor: CommandDescriptor<D>,
}

impl<D> RootApplication<D> {
    /// Name of the executable invocation, independent of the Rust handler name.
    pub fn name(&self) -> &str {
        self.application.identity.name()
    }

    pub(crate) fn services(&self) -> Option<&FrozenServices> {
        self.application.services.as_ref()
    }

    /// Run one synchronous command from process arguments and return its status.
    pub fn run(self) -> ExitCode {
        write_process_result(execute_root(
            &self,
            self.application.version.as_deref(),
            std::env::args_os(),
        ))
    }
}

/// A validated hierarchical application, without a standalone root command.
pub struct CommandApplication {
    application: Application,
    commands: CommandSet,
}

impl CommandApplication {
    /// Select and run one synchronous leaf from process arguments.
    pub fn run(self) -> ExitCode {
        write_process_result(execute_application(
            self.application.identity.name(),
            &self.commands,
            self.commands.global_flags(),
            self.application.services.as_ref(),
            self.application.version.as_deref(),
            std::env::args_os(),
        ))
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
