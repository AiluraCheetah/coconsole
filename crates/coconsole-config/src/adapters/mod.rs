//! Source adapters shipped with this crate.
//!
//! Stage 07 ships the TOML file adapter here as the default; the
//! environment (07.08) and explicit-override (07.10) adapters join
//! it as their substages land. Other formats stay external work
//! against the [`crate::ConfigSource`] contract.

pub mod toml;
