//! The format-neutral source adapter contract (07.04).
//!
//! An external developer implements [`ConfigSource`] for a new
//! configuration format and produces a [`SourceDocument`]: a tree of
//! this crate's own [`Value`] enum bounded by a root table. Merge,
//! validation, and provenance code (07.11 onward) consume only that
//! neutral tree; no file-format value type appears in this module,
//! so adapters never leak their format's model into the core
//! contract. Each adapter translates its own syntax toward the
//! tree as written — TOML keys and tables map as written, and any
//! other format's mappings are owned by that adapter.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::error::ConfigError;

/// A format-neutral configuration value.
///
/// This is the crate's own value model, deliberately independent of
/// any file format: an adapter that parses JSON, TOML, or anything
/// else converts into these variants and nothing else. Tables are
/// `BTreeMap`s so iteration order is deterministic and independent
/// of the source format's map. There is no datetime variant
/// (ADR-33 duty 6): TOML datetimes extract as [`Value::String`]
/// holding their TOML textual form.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    /// No value. External formats with an explicit null use this;
    /// TOML itself has no null literal.
    #[default]
    Null,
    /// A boolean.
    Bool(bool),
    /// A signed 64-bit integer.
    Int(i64),
    /// A 64-bit float. Special values (`inf`, `nan`) are preserved
    /// as parsed; note `NaN != NaN` under `PartialEq`.
    Float(f64),
    /// A string.
    String(String),
    /// An ordered sequence of values.
    Array(Vec<Value>),
    /// A named set of values, keyed as written in the source. A key
    /// containing a dot (for example a quoted TOML `"a.b"`) stays a
    /// single map segment here; canonical-path joining belongs to
    /// the merge/provenance layers, not to the document tree.
    Table(BTreeMap<String, Value>),
}

impl Value {
    /// The boolean payload, if this is a [`Value::Bool`].
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// The integer payload, if this is a [`Value::Int`].
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(value) => Some(*value),
            _ => None,
        }
    }

    /// The float payload, if this is a [`Value::Float`].
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Float(value) => Some(*value),
            _ => None,
        }
    }

    /// The string payload, if this is a [`Value::String`].
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    /// The array payload, if this is a [`Value::Array`].
    pub fn as_array(&self) -> Option<&Vec<Value>> {
        match self {
            Self::Array(value) => Some(value),
            _ => None,
        }
    }

    /// The table payload, if this is a [`Value::Table`].
    pub fn as_table(&self) -> Option<&BTreeMap<String, Value>> {
        match self {
            Self::Table(value) => Some(value),
            _ => None,
        }
    }
}

/// Identifies the source that won a document or a value, for
/// provenance (07.13) and redacted diagnostics.
///
/// The `label` is a developer-chosen source name (for example
/// `"project"`, `"environment"`, or a downstream layer name) and
/// the optional `path` is the file the source read, when it read
/// one. Labels are names, never values: putting a configuration
/// value in a label would defeat error redaction, which treats the
/// origin as safe to display.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct SourceOrigin {
    label: String,
    path: Option<PathBuf>,
}

impl SourceOrigin {
    /// An origin with only a label (for sources that read no file,
    /// such as an environment snapshot or explicit overrides).
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            path: None,
        }
    }

    /// An origin naming a layer and the file it read.
    pub fn with_path(label: impl Into<String>, path: impl AsRef<Path>) -> Self {
        Self {
            label: label.into(),
            path: Some(path.as_ref().to_path_buf()),
        }
    }

    /// The developer-chosen source name.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The file this source read, if it read one.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

impl fmt::Display for SourceOrigin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.label)?;
        if let Some(path) = &self.path {
            let rendered = path.display().to_string();
            if rendered != self.label {
                write!(f, " ({rendered})")?;
            }
        }
        Ok(())
    }
}

/// One loaded configuration source: its [`SourceOrigin`] plus the
/// neutral document tree it produced.
///
/// The root is a table by construction (it is a
/// `BTreeMap<String, Value>`, not a [`Value`] an adapter could fill
/// with a scalar), so every document is a set of key paths to
/// values. Wrap it in [`Value::Table`] when a merge consumer needs
/// the whole tree as a single value.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceDocument {
    origin: SourceOrigin,
    root: BTreeMap<String, Value>,
}

impl SourceDocument {
    /// A document from `origin` with the given root table.
    pub fn new(origin: SourceOrigin, root: BTreeMap<String, Value>) -> Self {
        Self { origin, root }
    }

    /// The source that produced this document.
    pub fn origin(&self) -> &SourceOrigin {
        &self.origin
    }

    /// The root table: top-level keys as written in the source.
    pub fn root(&self) -> &BTreeMap<String, Value> {
        &self.root
    }

    /// Consumes the document, returning only its root table.
    pub fn into_root(self) -> BTreeMap<String, Value> {
        self.root
    }
}

/// Normalizes an extension for the gate: a leading dot is dropped
/// and ASCII case is folded, so `"toml"`, `".toml"`, and `"TOML"`
/// all compare equal.
pub(crate) fn normalize_extension(extension: &str) -> String {
    extension
        .strip_prefix('.')
        .unwrap_or(extension)
        .to_ascii_lowercase()
}

/// A configuration source an adapter implements (07.04 extension
/// surface). External adapters implement this trait against the
/// public API alone; the conformance kit in `tests/` validates the
/// result.
///
/// `load` is synchronous. Implementations must return errors that
/// carry no secret values (see [`ConfigError`]): the trait's
/// extension gate and the error enum are built so a correctly
/// written adapter cannot leak file contents through diagnostics.
pub trait ConfigSource: Send + Sync {
    /// The origin stamped on everything this source produces.
    fn origin(&self) -> SourceOrigin;

    /// The file extensions this source parses, without regard to
    /// case or a leading dot (for example `&["toml"]`).
    ///
    /// The default declares no extensions: a source with no file
    /// syntax (an in-memory snapshot, for instance) rejects every
    /// path that carries an extension at the gate, while an
    /// extensionless path still passes (the parser alone decides
    /// there), so such a source is normally loaded directly rather
    /// than through a path. File-based adapters override this.
    fn supported_extensions(&self) -> &[&str] {
        &[]
    }

    /// The pre-parse extension gate: decides whether `path` may be
    /// handed to this source's parser at all.
    ///
    /// A path with no extension always passes — the parser alone
    /// decides validity there. A path whose extension is not in
    /// [`ConfigSource::supported_extensions`] fails before any
    /// parsing, so an unsupported file (for example `.env` where
    /// TOML is expected) is rejected unread.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::UnsupportedExtension`] when `path`
    /// carries an extension this source does not declare.
    fn check_extension(&self, path: &Path) -> Result<(), ConfigError> {
        let Some(extension) = path.extension() else {
            return Ok(());
        };
        let found = normalize_extension(&extension.to_string_lossy());
        let supported: Vec<String> = self
            .supported_extensions()
            .iter()
            .map(|declared| normalize_extension(declared))
            .collect();
        if supported.iter().any(|declared| declared == &found) {
            Ok(())
        } else {
            Err(ConfigError::UnsupportedExtension {
                origin: self.origin(),
                extension: found,
                supported,
            })
        }
    }

    /// Loads this source into a neutral [`SourceDocument`].
    ///
    /// Implementations stamp the returned document with
    /// [`ConfigSource::origin`]; the loader relies on that stamp
    /// for provenance. File-based implementations should run
    /// [`ConfigSource::check_extension`] before reading or parsing,
    /// so the gate holds even when `load` is called directly.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] redacted by construction: it may
    /// name the source, a file, an extension, or a line/column
    /// position, but never a configuration value.
    fn load(&self) -> Result<SourceDocument, ConfigError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_display_should_name_label_and_path() {
        let origin = SourceOrigin::with_path("project", Path::new("/tmp/app/config.toml"));
        assert_eq!(origin.to_string(), "project (/tmp/app/config.toml)");
        assert_eq!(origin.label(), "project");
        assert_eq!(origin.path(), Some(Path::new("/tmp/app/config.toml")));
    }

    #[test]
    fn origin_display_should_not_repeat_path_when_label_is_the_path() {
        let origin =
            SourceOrigin::with_path("/tmp/app/config.toml", Path::new("/tmp/app/config.toml"));
        assert_eq!(origin.to_string(), "/tmp/app/config.toml");
    }

    #[test]
    fn value_should_default_to_null_and_report_payloads() {
        assert_eq!(Value::default(), Value::Null);
        assert_eq!(Value::Int(3).as_i64(), Some(3));
        assert_eq!(Value::Int(3).as_str(), None);
        assert_eq!(Value::Bool(true).as_bool(), Some(true));
        assert_eq!(Value::Float(1.5).as_f64(), Some(1.5));
        assert_eq!(Value::String("x".to_owned()).as_str(), Some("x"));
        assert_eq!(Value::Null.as_array(), None);
        assert_eq!(Value::Null.as_table(), None);
    }

    #[test]
    fn normalize_extension_should_fold_case_and_leading_dot() {
        assert_eq!(normalize_extension("toml"), "toml");
        assert_eq!(normalize_extension(".TOML"), "toml");
        assert_eq!(normalize_extension("Env"), "env");
    }
}
