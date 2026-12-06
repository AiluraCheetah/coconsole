//! Parser- and runtime-neutral application composition contracts.
//!
//! Application identity and the choice between a root command and explicitly
//! composed commands live here. Persistent configuration loading and storage
//! remain the responsibility of `coconsole-config`.

pub mod capability;
pub mod command;
pub mod error;
pub mod lifecycle;
pub mod metadata;
pub mod outcome;

/// Stable identity carried from application composition into invocation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApplicationIdentity {
    name: String,
}

impl ApplicationIdentity {
    /// Creates an identity for parser-neutral application composition.
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }

    /// The application name used as its user-facing invocation identity.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// An application identity that can be completed with one composition input.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Application {
    identity: ApplicationIdentity,
}

impl Application {
    /// Begin composing an application with its user-facing name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            identity: ApplicationIdentity::new(name),
        }
    }

    /// Complete an application with one root command and no subcommands.
    pub fn root<C>(self, command: C) -> ComposedApplication<C> {
        ComposedApplication {
            identity: self.identity,
            composition: ApplicationComposition::Root(command),
        }
    }

    /// Complete an application with an explicitly composed command set.
    pub fn commands<C>(self, commands: C) -> ComposedApplication<C> {
        ComposedApplication {
            identity: self.identity,
            composition: ApplicationComposition::Commands(commands),
        }
    }
}

/// A composed application, parameterized by its composition input.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComposedApplication<C> {
    identity: ApplicationIdentity,
    composition: ApplicationComposition<C>,
}

impl<C> ComposedApplication<C> {
    /// The identity selected for this application.
    pub fn identity(&self) -> &ApplicationIdentity {
        &self.identity
    }

    /// The root or explicitly composed command input.
    pub fn composition(&self) -> &ApplicationComposition<C> {
        &self.composition
    }
}

/// Distinguishes the approved root-only model from explicit command composition.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ApplicationComposition<C> {
    /// One root command without subcommands.
    Root(C),
    /// A command set assembled explicitly by the application.
    Commands(C),
}

#[cfg(test)]
mod tests {
    use super::{Application, ApplicationComposition};

    #[test]
    fn root_application_keeps_only_its_identity_and_root_input() {
        let application = Application::new("greet").root("greet-command");

        assert_eq!(application.identity().name(), "greet");
        assert_eq!(
            application.composition(),
            &ApplicationComposition::Root("greet-command")
        );
    }

    #[test]
    fn explicitly_composed_application_keeps_its_command_set_input() {
        let application = Application::new("tool").commands(["build", "check"]);

        assert_eq!(application.identity().name(), "tool");
        assert_eq!(
            application.composition(),
            &ApplicationComposition::Commands(["build", "check"])
        );
    }
}
