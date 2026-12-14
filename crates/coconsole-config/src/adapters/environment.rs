//! The environment source adapter (07.08).
//!
//! The environment is one configuration source among others, so it
//! enters the loader through the same [`ConfigSource`] contract as
//! a configuration file: `load` produces a [`SourceDocument`] over
//! the neutral [`Value`] tree, stamped with this source's
//! [`SourceOrigin`], exactly like [`super::toml::TomlFileSource`]
//! over a TOML
//! file. Merge, validation, and provenance consume that document
//! without knowing whether it came from a file, the environment,
//! or a future external format adapter (JSON, dotenv, ...) written
//! against the same trait.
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

use std::collections::BTreeMap;

use crate::environment::Environment;
use crate::error::ConfigError;
use crate::source::{ConfigSource, SourceDocument, SourceOrigin, Value};

/// A [`ConfigSource`] over an injectable [`Environment`] provider.
///
/// The provider is the production [`ProcessEnvironment`](crate::ProcessEnvironment)
/// in a composed application and a fake in tests; the mapping
/// pairs each consulted variable name with the document key it
/// becomes, in declaration order. When two mappings name the same
/// document key, the later present entry wins; an absent later
/// mapping does not erase an earlier present one.
pub struct EnvironmentSource {
    origin: SourceOrigin,
    provider: Box<dyn Environment>,
    mappings: Vec<(String, String)>,
}

impl EnvironmentSource {
    /// A source over `provider` whose origin is the canonical
    /// environment layer name, `"environment"`.
    pub fn new(provider: Box<dyn Environment>, mappings: Vec<(String, String)>) -> Self {
        Self::with_label("environment", provider, mappings)
    }

    /// A source over `provider` stamped with a layer `label`
    /// (for example `"environment"`), supplied by the loader
    /// substages that own the layer name.
    pub fn with_label(
        label: impl Into<String>,
        provider: Box<dyn Environment>,
        mappings: Vec<(String, String)>,
    ) -> Self {
        Self {
            origin: SourceOrigin::new(label),
            provider,
            mappings,
        }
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
        for (variable, key) in &self.mappings {
            match snapshot.get(variable) {
                Ok(Some(value)) => {
                    root.insert(key.clone(), Value::String(value.to_owned()));
                }
                Ok(None) => {}
                // Snapshot reads are stamped with the environment
                // layer; restamp onto this source's origin so the
                // document's provenance names the actual source.
                Err(ConfigError::NonUtf8Value { variable, .. }) => {
                    return Err(ConfigError::NonUtf8Value {
                        origin: self.origin.clone(),
                        variable,
                    });
                }
                Err(error) => return Err(error),
            }
        }
        Ok(SourceDocument::new(self.origin.clone(), root))
    }
}
