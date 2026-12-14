//! Typed configuration for Coconsole applications.
//!
//! Stage 07 lands in substage order. Available now: the
//! declaration contract (07.03, #99) — the [`Config`] trait and
//! its [`FieldMetadata`], implemented by `#[derive(Config)]`
//! through the facade macro pattern — and the format-neutral
//! source adapter contract (07.04, #100, SPEC-18–SPEC-20): a
//! developer implements [`ConfigSource`] for a configuration
//! format and produces a [`SourceDocument`] — a tree of this
//! crate's own [`Value`] enum stamped with a [`SourceOrigin`] —
//! without the core ever seeing that format's types. Failures
//! are [`ConfigError`]s redacted by construction: they may name
//! the source, a file, an extension, or a line/column, but never
//! a configuration value. Merging those documents per SPEC-19 is
//! [`merge_layers`] (07.11).
//!
//! ```rust
//! use coconsole_config::{ConfigSource, TomlFileSource};
//!
//! let source = TomlFileSource::with_label("project", "config.toml");
//! assert_eq!(source.supported_extensions(), ["toml"]);
//! assert!(source.check_extension(source.path()).is_ok());
//! ```
//!
//! The shipped default adapter is [`TomlFileSource`]: it reads
//! one real TOML file, rejects unsupported extensions before
//! parsing (a path without an extension is decided by the TOML
//! parser alone), and converts the document to the neutral tree
//! with keys and tables as written.
//!
//! Merging is implemented (07.11, #104): [`merge_layers`] and the
//! [`LayerStack`] precedence helper run SPEC-19 layer merging on
//! the ADR-33-selected `config` engine behind a stamped-source
//! wrapper owned by this crate, over neutral documents only,
//! returning the merged tree, stamped leaf origins, and per-layer
//! snapshot diffs. Later substages build merged-configuration
//! validation (07.12) and the provenance query surface (07.13) on
//! those inputs, and typed loading on the declaration metadata;
//! environment and override adapters (07.08–07.10), path
//! resolution (07.14), and the TOML store (07.16+) are not
//! implemented yet. The conformance kit under `tests/`
//! (`tests/conformance.rs` with helpers in `tests/common/mod.rs`)
//! shows external adapter authors how to validate an adapter
//! against the source contract.
//!
//! Validation is opt-in: enable the `validation` feature
//! to use `#[validate(...)]` on config fields; without it
//! no validation crate (or garde) enters the tree and the
//! declaration surface is exactly as below.
//!
//! This crate never depends on the facade: consumers derive
//! `Config` via the facade re-export, and the generated code
//! names this crate's trait through the consumer's own
//! dependency on `coconsole-config`.

pub mod adapters;
pub mod declaration;
mod error;
mod merge;
mod source;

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

pub use adapters::toml::TomlFileSource;
pub use declaration::{Config, FieldMetadata};
pub use error::ConfigError;
pub use merge::{LayerDiff, LayerStack, MergeError, MergedConfiguration, merge_layers};
pub use source::{ConfigSource, SourceDocument, SourceOrigin, Value};
