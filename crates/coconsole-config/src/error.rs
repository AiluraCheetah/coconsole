//! Redacted configuration load errors (07.04).
//!
//! `ConfigError` is redacted by construction: every variant carries
//! only data that is safe to display — the source origin (a layer
//! name and optionally a file path), an I/O `ErrorKind`, a
//! line/column position, an extension name, an environment
//! variable name, or a developer-authored static reason. There is
//! deliberately no variant for upstream error text, file contents,
//! or configuration values, and no
//! `#[source]` chain forwarding an upstream error: upstream
//! diagnostics quote offending lines and values (observed leaking
//! sentinel secrets in the 07.01 spike, ADR-33 duty 3), so adapters
//! rebuild their failures into these variants instead of forwarding
//! them.
//!
//! `Display` is implemented manually, with this note as its recorded
//! reason (`references/coding-standard.md` §5): the `Parse` arm must
//! render its optional line/column only when present, and keeping
//! every arm in one hand-written `fmt` block makes this module the
//! single format site an auditor has to read to verify redaction.
//! That reason replaces the plan's `thiserror` default for this one
//! type; the rest of the workspace keeps deriving.

use std::error::Error;
use std::fmt;
use std::io::ErrorKind;

use crate::source::SourceOrigin;

/// A configuration source failure, redacted by construction.
///
/// Match on the variant for machine handling (skip a missing user
/// file, report a parse position, list supported extensions);
/// display it freely — it cannot contain a secret value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConfigError {
    /// The source could not be read (missing file, permission, a
    /// directory in place of a file, invalid UTF-8, ...). Only the
    /// I/O kind is kept; the upstream message and its source chain
    /// are discarded.
    Io {
        /// The source that failed.
        origin: SourceOrigin,
        /// The kind of the underlying I/O failure.
        kind: ErrorKind,
    },
    /// The source's syntax was rejected. Only the position is kept,
    /// never the offending line or anything from it.
    Parse {
        /// The source that failed.
        origin: SourceOrigin,
        /// 1-based line of the failure, when the parser reported one.
        line: Option<usize>,
        /// 1-based byte column within the line, when reported.
        column: Option<usize>,
    },
    /// A path's extension is not one this source parses. Raised by
    /// the pre-parse gate before the file is read.
    UnsupportedExtension {
        /// The source that was asked to parse the path.
        origin: SourceOrigin,
        /// The path's extension, normalized (lowercase, no dot).
        extension: String,
        /// The extensions the source does support, normalized the
        /// same way; empty when the source declares none.
        supported: Vec<String>,
    },
    /// The source produced or was handed a document its own rules
    /// reject, for a developer-authored reason. The reason is a
    /// `&'static str` literal so it cannot interpolate a runtime
    /// value — above all, never a configuration value.
    InvalidDocument {
        /// The source that failed.
        origin: SourceOrigin,
        /// A static, value-free description of the invalidity.
        reason: &'static str,
    },
    /// A consulted environment variable's value is not valid UTF-8
    /// (07.08). Only the variable's name is kept — a name is safe
    /// to display like an extension; the offending value is never
    /// stored, let alone reported.
    NonUtf8Value {
        /// The source that failed.
        origin: SourceOrigin,
        /// The consulted variable's name.
        variable: String,
    },
}

impl ConfigError {
    /// The origin of the source that produced this error.
    pub fn origin(&self) -> &SourceOrigin {
        match self {
            Self::Io { origin, .. }
            | Self::Parse { origin, .. }
            | Self::UnsupportedExtension { origin, .. }
            | Self::InvalidDocument { origin, .. }
            | Self::NonUtf8Value { origin, .. } => origin,
        }
    }

    /// The same failure, stamped with `origin`.
    ///
    /// Adapter-internal reads can produce an error stamped with a
    /// canonical layer origin; the source that surfaces it
    /// restamps onto its own [`ConfigSource::origin`](crate::ConfigSource::origin)
    /// so provenance names the actual source. Every variant is
    /// restamped here, in this one place, so no call site can
    /// forget a kind when variants are added.
    pub fn with_origin(self, origin: SourceOrigin) -> Self {
        match self {
            Self::Io { kind, .. } => Self::Io { origin, kind },
            Self::Parse { line, column, .. } => Self::Parse {
                origin,
                line,
                column,
            },
            Self::UnsupportedExtension {
                extension,
                supported,
                ..
            } => Self::UnsupportedExtension {
                origin,
                extension,
                supported,
            },
            Self::InvalidDocument { reason, .. } => Self::InvalidDocument { origin, reason },
            Self::NonUtf8Value { variable, .. } => Self::NonUtf8Value { origin, variable },
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { origin, kind } => {
                write!(f, "configuration source {origin} could not be read: {kind}")
            }
            Self::Parse {
                origin,
                line,
                column,
            } => {
                write!(f, "configuration source {origin} could not be parsed")?;
                match (line, column) {
                    (Some(line), Some(column)) => {
                        write!(f, " at line {line}, column {column}")
                    }
                    (Some(line), None) => write!(f, " at line {line}"),
                    (None, Some(column)) => write!(f, " at column {column}"),
                    (None, None) => Ok(()),
                }
            }
            Self::UnsupportedExtension {
                origin,
                extension,
                supported,
            } => {
                let supported = if supported.is_empty() {
                    "none".to_owned()
                } else {
                    supported.join(", ")
                };
                write!(
                    f,
                    "configuration source {origin} does not support extension \
                     '{extension}' (supported: {supported})"
                )
            }
            Self::InvalidDocument { origin, reason } => {
                write!(f, "configuration source {origin} is invalid: {reason}")
            }
            Self::NonUtf8Value { origin, variable } => {
                write!(
                    f,
                    "configuration source {origin} has a non-UTF-8 value in \
                     environment variable `{variable}`"
                )
            }
        }
    }
}

impl Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin() -> SourceOrigin {
        SourceOrigin::with_path("project", "/tmp/app/config.toml")
    }

    #[test]
    fn display_should_render_each_variant_without_values() {
        // The kind's own wording is std's, so only our prefix is
        // pinned here; the other arms pin our full prose.
        let io = ConfigError::Io {
            origin: origin(),
            kind: ErrorKind::NotFound,
        }
        .to_string();
        assert!(
            io.starts_with(
                "configuration source project (/tmp/app/config.toml) could not be read: "
            ),
            "unexpected io display: {io}"
        );
        assert_eq!(
            ConfigError::Parse {
                origin: origin(),
                line: Some(3),
                column: Some(7),
            }
            .to_string(),
            "configuration source project (/tmp/app/config.toml) \
             could not be parsed at line 3, column 7"
        );
        assert_eq!(
            ConfigError::Parse {
                origin: origin(),
                line: None,
                column: None,
            }
            .to_string(),
            "configuration source project (/tmp/app/config.toml) could not be parsed"
        );
        assert_eq!(
            ConfigError::UnsupportedExtension {
                origin: origin(),
                extension: "env".to_owned(),
                supported: vec!["toml".to_owned()],
            }
            .to_string(),
            "configuration source project (/tmp/app/config.toml) does not support \
             extension 'env' (supported: toml)"
        );
        assert_eq!(
            ConfigError::InvalidDocument {
                origin: origin(),
                reason: "root must be a table",
            }
            .to_string(),
            "configuration source project (/tmp/app/config.toml) \
             is invalid: root must be a table"
        );
    }

    #[test]
    fn unsupported_extension_display_should_say_none_when_none_declared() {
        let error = ConfigError::UnsupportedExtension {
            origin: SourceOrigin::new("environment"),
            extension: "toml".to_owned(),
            supported: Vec::new(),
        };
        assert_eq!(
            error.to_string(),
            "configuration source environment does not support \
             extension 'toml' (supported: none)"
        );
        assert_eq!(error.origin().label(), "environment");
    }

    #[test]
    fn non_utf8_value_display_should_name_the_variable_without_a_value() {
        let error = ConfigError::NonUtf8Value {
            origin: SourceOrigin::new("environment"),
            variable: "APP_TOKEN".to_owned(),
        };
        assert_eq!(
            error.to_string(),
            "configuration source environment has a non-UTF-8 value in \
             environment variable `APP_TOKEN`"
        );
        assert_eq!(error.origin().label(), "environment");
    }

    #[test]
    fn with_origin_should_preserve_every_variant_payload() {
        let canonical = SourceOrigin::with_path("environment", "/tmp/layer.env");
        let custom = SourceOrigin::new("custom-env");
        let cases = [
            (
                ConfigError::Io {
                    origin: canonical.clone(),
                    kind: ErrorKind::NotFound,
                },
                ConfigError::Io {
                    origin: custom.clone(),
                    kind: ErrorKind::NotFound,
                },
            ),
            (
                ConfigError::Parse {
                    origin: canonical.clone(),
                    line: Some(9),
                    column: Some(4),
                },
                ConfigError::Parse {
                    origin: custom.clone(),
                    line: Some(9),
                    column: Some(4),
                },
            ),
            (
                ConfigError::UnsupportedExtension {
                    origin: canonical.clone(),
                    extension: "env".to_owned(),
                    supported: vec!["toml".to_owned()],
                },
                ConfigError::UnsupportedExtension {
                    origin: custom.clone(),
                    extension: "env".to_owned(),
                    supported: vec!["toml".to_owned()],
                },
            ),
            (
                ConfigError::InvalidDocument {
                    origin: canonical.clone(),
                    reason: "root must be a table",
                },
                ConfigError::InvalidDocument {
                    origin: custom.clone(),
                    reason: "root must be a table",
                },
            ),
            (
                ConfigError::NonUtf8Value {
                    origin: canonical.clone(),
                    variable: "APP_TOKEN".to_owned(),
                },
                ConfigError::NonUtf8Value {
                    origin: custom.clone(),
                    variable: "APP_TOKEN".to_owned(),
                },
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(error.with_origin(custom.clone()), expected);
        }
    }
}
