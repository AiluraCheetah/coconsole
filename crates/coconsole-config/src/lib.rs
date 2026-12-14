//! Typed configuration for Coconsole applications.
//!
//! Stage 07 lands in substage order. Available now (07.03, #99):
//! the declaration contract — the [`Config`] trait and its
//! [`FieldMetadata`] — implemented by `#[derive(Config)]` through
//! the facade macro pattern. Loading, merging, environment
//! mapping, provenance, and persistence build on that metadata in
//! later substages (07.04 onward) and are not implemented yet; see
//! this crate's README and the Stage 07 plan for the recorded
//! sequence.
//!
//! Validation is opt-in: enable the `validation` feature
//! to use `#[validate(...)]` on config fields; without it
//! no validation crate (or garde) enters the tree and the
//! declaration surface is exactly as below.
//!
//! This crate never depends on the facade: consumers derive
//! `Config` via the facade re-export, and the generated code names
//! this crate's trait through the consumer's own dependency on
//! `coconsole-config`.

pub mod declaration;

/// Per-type validation entry points and the canonical
/// `ValidationError`/`Validator` contract, re-exported from
/// the independent `coconsole-validation` crate when the
/// `validation` feature is on, so generated code can route
/// spelled primitive fields to their subtype validators
/// (`types::int`, `types::float`, ...). With the feature
/// off (the default) none of this exists and `Config`
/// reports the fallback `ValidationError` owned by
/// `declaration` (identical API).
#[cfg(feature = "validation")]
pub use coconsole_validation::{ValidationError, Validator, types};

#[cfg(not(feature = "validation"))]
pub use declaration::ValidationError;

pub use declaration::{Config, FieldMetadata};
