//! Unified composition error.
//!
//! Composition steps return three disjoint error types, and the
//! terminal `run*` entry points return only `ExitCode`. This type gives
//! composition one funnel through `?` conversion and `render_and_exit()`.

use std::process::ExitCode;

use thiserror::Error;

use crate::ServiceRegistrationError;
use crate::commands::RegistrationError;
use crate::hooks::HookRegistrationError;

/// Any failure that prevents a valid application from being composed:
/// command registration, hook registration, or service registration.
#[derive(Debug, Error)]
pub enum CompositionError {
    /// Command declarations were invalid.
    #[error("command registration failed: {0:?}")]
    Registration(#[from] RegistrationError),
    /// Hook declarations were invalid.
    #[error("hook registration failed: {0:?}")]
    Hooks(#[from] HookRegistrationError),
    /// Service declarations were invalid.
    #[error("service registration failed: {0:?}")]
    Services(#[from] ServiceRegistrationError),
}

impl CompositionError {
    /// The process status for a composition failure.
    pub fn exit_code(&self) -> ExitCode {
        ExitCode::FAILURE
    }

    /// Reports this failure on stderr and returns its exit code, so a
    /// `main` can funnel every composition step through `?` and finish
    /// with `Err(err) => err.render_and_exit()` instead of panicking.
    pub fn render_and_exit(&self) -> ExitCode {
        eprintln!("{self}");
        self.exit_code()
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use crate::{
        CompositionError, HookKind, HookRegistrationError, RegistrationError,
        ServiceRegistrationError,
    };

    #[test]
    fn composition_error_keeps_debug_display_and_source() {
        let command = CompositionError::from(RegistrationError::DuplicateGlobalGroup);
        assert_eq!(
            command.to_string(),
            format!(
                "command registration failed: {:?}",
                RegistrationError::DuplicateGlobalGroup
            )
        );
        assert!(command.source().is_some());

        let hook = CompositionError::from(HookRegistrationError::DuplicateRegistration {
            kind: HookKind::Before,
            name: "h",
        });
        assert!(hook.to_string().starts_with("hook registration failed: "));
        assert!(hook.source().is_some());

        let service = CompositionError::from(ServiceRegistrationError::Duplicate { name: "s" });
        assert_eq!(
            service.to_string(),
            format!(
                "service registration failed: {:?}",
                ServiceRegistrationError::Duplicate { name: "s" }
            )
        );
        assert!(service.source().is_some());
    }
}
