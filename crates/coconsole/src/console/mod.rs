//! The composed `Console` facade and the stream roles behind it.
//!
//! A [`Streams`] value holds one injectable source/sink per role,
//! composed into `Console` at the construction boundary. Each role
//! sits behind its own lock; the capability and terminal snapshots are
//! captured once at composition and carried beside the streams.
//! Noninteractive reads fail closed with the classified outcome before
//! reading; interactive reads may block.

/// Fixed message of the classified unavailable-input outcome.
const INPUT_UNAVAILABLE_MESSAGE: &str = "input unavailable: noninteractive mode";

mod diagnostic_capture;

pub(crate) use diagnostic_capture::{
    DiagnosticCapture, DiagnosticCaptureFuture, surface_dropped_diagnostics,
};

mod facade;
mod streams;
mod styling;
mod terminal_capabilities;

pub use facade::Console;
pub(crate) use streams::lock;
pub use streams::{ConsoleInput, Streams};
pub use styling::{ColorChoice, MessageLevel};
pub use terminal_capabilities::TerminalCapabilities;

mod terminal_environment;

pub use terminal_environment::TerminalEnvironment;

mod vt_activation;

#[cfg(test)]
mod tests;
