//! Source adapters shipped with this crate.
//!
//! Stage 07 ships the TOML file adapter here as the default and
//! the environment snapshot adapter (07.08) beside it, behind
//! the off-by-default `environment` feature; the
//! explicit-override adapter (07.10) joins as its substage lands.
//! Other file formats (JSON, dotenv, ...) stay external work
//! against the [`crate::ConfigSource`] contract.

#[cfg(feature = "environment")]
pub mod environment;
pub mod toml;
