//! The environment source adapter (07.08).
//!
//! The environment is one configuration source among others, so it
//! enters the loader through the same [`ConfigSource`] contract as
//! a configuration file: `load` produces a [`SourceDocument`] over
//! the neutral [`Value`] tree, stamped with this source's
//! [`SourceOrigin`], exactly like [`super::toml::TomlFileSource`]
//! over a TOML file. Merge, validation, and provenance consume
//! that document without knowing whether it came from a file, the
//! environment, or a future external format adapter (JSON, dotenv,
//! ...) written against the same trait.
//!
//! Each `load` takes exactly one fresh snapshot from the
//! [`Environment`] provider and reads every mapped variable from
//! it, mirroring how the TOML adapter re-reads its file per load:
//! reloads see current values, one load never observes a
//! mid-operation mutation.
//!
//! Which variables map to which document keys is an explicit
//! mapping supplied by the caller — var name to document key, as
//! written. Generating that mapping from declaration metadata
//! (application prefix, `__` per level, per-field overrides) and
//! coercing the string values to declared types is the 07.09
//! environment-mapping substage; until it lands, this adapter is
//! the uniform seam it plugs into. Absent mapped variables are
//! omitted from the document (a lower layer wins at merge time);
//! present-but-empty values are included as empty strings; a
//! consulted non-UTF-8 value fails the load with a redacted
//! [`ConfigError::NonUtf8Value`] carrying no offending bytes.
//!
//! # Examples
//!
//! ```
//! use coconsole_config::{
//!     ConfigSource, Environment, EnvironmentMapping, EnvironmentSnapshot, EnvironmentSource,
//!     Value,
//! };
//!
//! struct Fake;
//!
//! impl Environment for Fake {
//!     fn snapshot(&self) -> EnvironmentSnapshot {
//!         EnvironmentSnapshot::from_pairs([("APP_NAME", "demo"), ("APP_EMPTY", "")])
//!     }
//! }
//!
//! let source = EnvironmentSource::new(Box::new(Fake), [
//!     EnvironmentMapping::new("APP_NAME", "app.name"),
//!     EnvironmentMapping::new("APP_EMPTY", "app.empty"),
//!     EnvironmentMapping::new("APP_MISSING", "app.missing"),
//! ]);
//!
//! let document = source.load().unwrap();
//!
//! assert_eq!(document.origin().label(), "environment");
//! assert_eq!(document.root()["app.name"], Value::String("demo".to_owned()));
//! assert_eq!(document.root()["app.empty"], Value::String(String::new()));
//! // Absent variables are omitted: a lower layer wins at merge time.
//! assert!(!document.root().contains_key("app.missing"));
//! ```

use std::collections::BTreeMap;

use crate::environment::{Environment, ProcessEnvironment};
use crate::error::ConfigError;
use crate::source::{ConfigSource, SourceDocument, SourceOrigin, Value};

/// One consulted variable and the document key it becomes.
///
/// The two roles are distinct named fields behind accessors
/// (`variable()` / `key()`), so call sites read in domain terms
/// instead of carrying a positional string pair: `variable` is
/// the exact environment variable name read from the snapshot,
/// and `key` is the document key the value is stored under, as
/// written.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnvironmentMapping {
    variable: String,
    key: String,
}

impl EnvironmentMapping {
    /// A mapping from the variable named `variable` to the
    /// document key `key`.
    pub fn new(variable: impl Into<String>, key: impl Into<String>) -> Self {
        Self {
            variable: variable.into(),
            key: key.into(),
        }
    }

    /// The exact environment variable name this mapping consults.
    pub fn variable(&self) -> &str {
        &self.variable
    }

    /// The document key the consulted value is stored under.
    pub fn key(&self) -> &str {
        &self.key
    }
}

impl From<(&str, &str)> for EnvironmentMapping {
    fn from((variable, key): (&str, &str)) -> Self {
        Self::new(variable, key)
    }
}

impl From<(String, String)> for EnvironmentMapping {
    fn from((variable, key): (String, String)) -> Self {
        Self { variable, key }
    }
}

/// A [`ConfigSource`] over an injectable [`Environment`] provider.
///
/// The provider is the production [`ProcessEnvironment`] in a
/// composed application and a fake in tests; the mappings pair
/// each consulted variable name with the document key it becomes,
/// in declaration order. When two mappings name the same document
/// key, the later present entry wins; an absent later mapping
/// does not erase an earlier present one.
pub struct EnvironmentSource {
    origin: SourceOrigin,
    provider: Box<dyn Environment>,
    mappings: Vec<EnvironmentMapping>,
}

impl EnvironmentSource {
    /// A source over `provider` whose origin is the canonical
    /// environment layer name, `"environment"`.
    pub fn new(
        provider: Box<dyn Environment>,
        mappings: impl IntoIterator<Item = EnvironmentMapping>,
    ) -> Self {
        Self::with_label("environment", provider, mappings)
    }

    /// A source over `provider` stamped with a layer `label`
    /// (for example `"environment"`), supplied by the loader
    /// substages that own the layer name.
    pub fn with_label(
        label: impl Into<String>,
        provider: Box<dyn Environment>,
        mappings: impl IntoIterator<Item = EnvironmentMapping>,
    ) -> Self {
        Self {
            origin: SourceOrigin::new(label),
            provider,
            mappings: mappings.into_iter().collect(),
        }
    }

    /// A source over the process environment
    /// ([`ProcessEnvironment`]): the production composition form,
    /// with the canonical `"environment"` origin.
    ///
    /// # Examples
    ///
    /// ```
    /// use coconsole_config::{ConfigSource, EnvironmentMapping, EnvironmentSource};
    ///
    /// let source = EnvironmentSource::from_process([
    ///     EnvironmentMapping::new("APP_NAME", "app.name"),
    /// ]);
    ///
    /// let document = source.load().unwrap();
    /// assert_eq!(document.origin().label(), "environment");
    /// ```
    pub fn from_process(mappings: impl IntoIterator<Item = EnvironmentMapping>) -> Self {
        Self::new(Box::new(ProcessEnvironment), mappings)
    }

    /// A source over the process environment stamped with a layer
    /// `label`, supplied by the loader substages that own the
    /// layer name.
    pub fn from_process_with_label(
        label: impl Into<String>,
        mappings: impl IntoIterator<Item = EnvironmentMapping>,
    ) -> Self {
        Self::with_label(label, Box::new(ProcessEnvironment), mappings)
    }
}

impl ConfigSource for EnvironmentSource {
    fn origin(&self) -> SourceOrigin {
        self.origin.clone()
    }

    /// Builds the document from one fresh snapshot of the
    /// provider: present mapped variables become
    /// [`Value::String`] entries under their mapped keys, absent
    /// ones are omitted, and a consulted non-UTF-8 value fails the
    /// load. No extensions are declared (an in-memory source): a
    /// path carrying an extension is rejected at the gate, as for
    /// any source without file syntax.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::NonUtf8Value`] stamped with this
    /// source's origin when a mapped variable's value is not
    /// valid UTF-8. The error carries the variable name only,
    /// never the offending bytes.
    fn load(&self) -> Result<SourceDocument, ConfigError> {
        let snapshot = self.provider.snapshot();
        let mut root = BTreeMap::new();
        for mapping in &self.mappings {
            // Snapshot reads are stamped with the canonical
            // environment-layer origin; restamp onto this source's
            // origin so provenance (and the failure) names the
            // actual source that produced the document.
            let value = snapshot
                .get(mapping.variable())
                .map_err(|error| error.with_origin(self.origin.clone()))?;
            if let Some(value) = value {
                root.insert(mapping.key().to_owned(), Value::String(value.to_owned()));
            }
        }
        Ok(SourceDocument::new(self.origin.clone(), root))
    }
}
