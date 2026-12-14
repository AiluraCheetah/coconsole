//! The default TOML file adapter (07.04).
//!
//! Reads one real TOML file and converts it into the neutral
//! [`SourceDocument`] tree. Conversion rules: TOML strings,
//! integers, floats, booleans, arrays, and tables map onto the
//! matching [`Value`] variants; keys and tables map as written (a
//! quoted `"a.b"` key stays one segment of the table map); TOML
//! datetimes map to [`Value::String`] holding their TOML textual
//! form, because the neutral model has no datetime kind (ADR-33
//! duty 6). This module is the only place in the contract surface
//! that names `toml` types — the converted tree is format-free.
//!
//! Load failures are rebuilt as redacted [`ConfigError`]s:
//! extension rejection happens before the file is read, read
//! failures keep only their [`std::io::ErrorKind`], and parse
//! failures keep only the line/column position. The upstream
//! `toml` error (which quotes the offending line) is never
//! forwarded.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::ConfigError;
use crate::source::{ConfigSource, SourceDocument, SourceOrigin, Value};

/// A [`ConfigSource`] over one TOML file.
#[derive(Clone, Debug)]
pub struct TomlFileSource {
    origin: SourceOrigin,
    path: PathBuf,
}

impl TomlFileSource {
    /// A source over `path` whose origin is the path itself: the
    /// label is the path as written and the path is recorded
    /// alongside it.
    pub fn new(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref().to_path_buf();
        let label = path.display().to_string();
        let origin = SourceOrigin::with_path(label, &path);
        Self { origin, path }
    }

    /// A source over `path` stamped with a layer `label` (for
    /// example `"user"` or `"project"`, supplied by the loader
    /// substages that own those layers).
    pub fn with_label(label: impl Into<String>, path: impl AsRef<Path>) -> Self {
        let path = path.as_ref().to_path_buf();
        let origin = SourceOrigin::with_path(label, &path);
        Self { origin, path }
    }

    /// The file this source reads.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl ConfigSource for TomlFileSource {
    fn origin(&self) -> SourceOrigin {
        self.origin.clone()
    }

    fn supported_extensions(&self) -> &[&str] {
        &["toml"]
    }

    /// Loads the TOML file at [`TomlFileSource::path`].
    ///
    /// The extension gate runs before the file is read, so an
    /// unsupported extension is rejected unread; a path without an
    /// extension is decided by the TOML parser alone.
    ///
    /// # Errors
    ///
    /// - [`ConfigError::UnsupportedExtension`] if the path carries
    ///   an extension other than `toml` (case-insensitive).
    /// - [`ConfigError::Io`] if the file cannot be read as UTF-8
    ///   text (missing, a directory, invalid UTF-8, ...); only the
    ///   [`std::io::ErrorKind`] is kept.
    /// - [`ConfigError::Parse`] if the document is not valid TOML;
    ///   only the line/column position is kept, never the text.
    fn load(&self) -> Result<SourceDocument, ConfigError> {
        self.check_extension(&self.path)?;
        let text = fs::read_to_string(&self.path).map_err(|error| ConfigError::Io {
            origin: self.origin.clone(),
            kind: error.kind(),
        })?;
        let table = text.parse::<toml::Table>().map_err(|error| {
            parse_error(&self.origin, &text, error.span().map(|span| span.start))
        })?;
        Ok(SourceDocument::new(
            self.origin.clone(),
            convert_table(table),
        ))
    }
}

/// Rebuilds an upstream parse failure as a redacted
/// [`ConfigError::Parse`]: the position derived from the upstream
/// span, and nothing else from the upstream diagnostic.
fn parse_error(origin: &SourceOrigin, text: &str, span_start: Option<usize>) -> ConfigError {
    let (line, column) = match span_start {
        Some(start) => {
            let (line, column) = line_column(text, start);
            (Some(line), Some(column))
        }
        None => (None, None),
    };
    ConfigError::Parse {
        origin: origin.clone(),
        line,
        column,
    }
}

/// The 1-based (line, byte column) of byte offset `start` in
/// `text`, counted over bytes so a span landing mid-character
/// cannot panic. Uses `text` only to count newlines before the
/// offset; the content itself never reaches the error.
fn line_column(text: &str, start: usize) -> (usize, usize) {
    let upto = &text.as_bytes()[..start.min(text.len())];
    let line = upto.iter().filter(|byte| **byte == b'\n').count() + 1;
    let line_start = upto
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |index| index + 1);
    (line, upto.len() - line_start + 1)
}

fn convert_table(table: toml::Table) -> BTreeMap<String, Value> {
    table
        .into_iter()
        .map(|(key, value)| (key, convert_value(value)))
        .collect()
}

fn convert_value(value: toml::Value) -> Value {
    match value {
        toml::Value::String(text) => Value::String(text),
        toml::Value::Integer(number) => Value::Int(number),
        toml::Value::Float(number) => Value::Float(number),
        toml::Value::Boolean(flag) => Value::Bool(flag),
        // No neutral datetime kind (ADR-33 duty 6): the TOML
        // textual form is the value.
        toml::Value::Datetime(moment) => Value::String(moment.to_string()),
        toml::Value::Array(items) => Value::Array(items.into_iter().map(convert_value).collect()),
        toml::Value::Table(table) => Value::Table(convert_table(table)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_column_should_count_lines_and_byte_columns() {
        assert_eq!(line_column("abc", 0), (1, 1));
        assert_eq!(line_column("abc\ndef", 4), (2, 1));
        assert_eq!(line_column("abc\ndef", 6), (2, 3));
        assert_eq!(line_column("abc\ndef", 99), (2, 4));
    }

    #[test]
    fn parse_error_should_keep_position_only() {
        let error = parse_error(&SourceOrigin::new("project"), "ok = 1\nbroken = ", Some(11));
        assert_eq!(
            error,
            ConfigError::Parse {
                origin: SourceOrigin::new("project"),
                line: Some(2),
                column: Some(5),
            }
        );
    }
}
