//! Unified composition error.
//!
//! Composition steps currently return three disjoint error types while
//! the terminal `run*` entry points return only `ExitCode`, forcing
//! consumers to `.expect()` every composition step. This type gives
//! composition one funnel: convert with `?`, then `render_and_exit()`.

use std::error::Error;
use std::fmt;
use std::process::ExitCode;

use crate::ServiceRegistrationError;
use crate::commands::RegistrationError;
use crate::hooks::HookRegistrationError;

/// Any failure that prevents a valid application from being composed:
/// command registration, hook registration, or service registration.
#[derive(Debug)]
pub enum CompositionError {
    /// Command declarations were invalid.
    Registration(RegistrationError),
    /// Hook declarations were invalid.
    Hooks(HookRegistrationError),
    /// Service declarations were invalid.
    Services(ServiceRegistrationError),
}

impl fmt::Display for CompositionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Registration(error) => {
                write!(formatter, "command registration failed: {error:?}")
            }
            Self::Hooks(error) => write!(formatter, "hook registration failed: {error:?}"),
            Self::Services(error) => {
                write!(formatter, "service registration failed: {error:?}")
            }
        }
    }
}

impl Error for CompositionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Registration(error) => Some(error),
            Self::Hooks(error) => Some(error),
            Self::Services(error) => Some(error),
        }
    }
}

impl From<RegistrationError> for CompositionError {
    fn from(error: RegistrationError) -> Self {
        Self::Registration(error)
    }
}

impl From<HookRegistrationError> for CompositionError {
    fn from(error: HookRegistrationError) -> Self {
        Self::Hooks(error)
    }
}

impl From<ServiceRegistrationError> for CompositionError {
    fn from(error: ServiceRegistrationError) -> Self {
        Self::Services(error)
    }
}

impl CompositionError {
    /// The process status for a composition failure.
    pub fn exit_code(&self) -> ExitCode {
        ExitCode::FAILURE
    }

    /// Report this failure on stderr and return its exit code, so a
    /// `main` can funnel every composition step through `?` and finish
    /// with `Err(err) => err.render_and_exit()` instead of panicking.
    pub fn render_and_exit(&self) -> ExitCode {
        eprintln!("{self}");
        self.exit_code()
    }
}
