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

pub mod application;

#[cfg(test)]
pub(crate) mod test_support;

pub use application::{
    Application, ApplicationComposition, ApplicationIdentity, ComposedApplication,
};
