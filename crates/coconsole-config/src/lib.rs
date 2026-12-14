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
//! with keys and tables as written. Typed structs extract from
//! that tree through the ADR-33 approved engine construction
//! (07.02, #103): [`from_document`] / [`from_value`] convert the
//! neutral tree to stamped engine values and retrieve through
//! the engine's uniform `try_deserialize`; [`to_value`] uses a
//! small crate-local serializer because the engine serializer
//! splits dotted keys into paths and drops empty containers,
//! both violating the neutral contract. Extraction never
//! mutates the source document, so unknown fields survive
//! loading for the store substages; failures are rebuilt
//! [`DeserializeError`]s naming the retrieval root and expected
//! type (engine error text, which quotes values, is discarded).
//! Merging is implemented (07.11, #104): [`merge_layers`] and the
//! [`LayerStack`] precedence helper run SPEC-19 layer merging on
//! the same ADR-33-selected `config` engine behind a
//! stamped-source wrapper owned by this crate, over neutral
//! documents only, returning the merged tree, stamped leaf
//! origins, and per-layer snapshot diffs.
//! Path resolution (07.14) is also implemented: [`PathResolver`]
//! computes conventional, developer-declared, and explicit
//! user/project locations (with test-time root injection) for
//! the layer sources built later on it. The injectable
//! environment snapshot interface (07.08) is also available
//! behind the off-by-default `environment` feature — not every
//! application configures from the environment, so it is opt-in,
//! never implicit: through `Environment`, `EnvironmentSnapshot`,
//! and `ProcessEnvironment`, plus the `EnvironmentSource`
//! adapter that produces a [`SourceDocument`] through the same
//! [`ConfigSource`] contract as the file adapters. Later
//! substages build the loader assembly, merged-configuration
//! validation (07.12), and the provenance query surface (07.13)
//! on the declaration metadata and the neutral tree; generating
//! the environment mapping from declarations and coercing values
//! (07.09), the explicit-override adapter (07.10), and the TOML
//! store (07.16+) are not implemented yet. The conformance kit
//! under `tests/`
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
#[cfg(feature = "environment")]
pub mod environment;
mod error;
mod merge;
pub mod paths;
mod source;
pub mod typed;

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

#[cfg(feature = "environment")]
pub use adapters::environment::EnvironmentSource;
pub use adapters::toml::TomlFileSource;
pub use declaration::{Config, FieldMetadata};
#[cfg(feature = "environment")]
pub use environment::{Environment, EnvironmentSnapshot, ProcessEnvironment};
pub use error::ConfigError;
pub use merge::{LayerDiff, LayerStack, MergeError, MergedConfiguration, merge_layers};
pub use paths::{LocationOrigin, PathResolver, ResolvedLocation};
pub use source::{ConfigSource, SourceDocument, SourceOrigin, Value};
pub use typed::{DeserializeError, from_document, from_value, to_value};
