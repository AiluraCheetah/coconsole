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
