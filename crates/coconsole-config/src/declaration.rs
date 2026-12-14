//! Typed configuration declaration contract (07.03, #99).
//!
//! A consumer declares a plain serializable struct and derives
//! [`Config`] (the derive lives in `coconsole-macros` and is
//! re-exported by the facade; this crate owns the trait and the
//! metadata types, never the macro). The generated implementation
//! reports one [`FieldMetadata`] per leaf field, in declaration
//! order, with nested structs flattened under their field prefix.
//! Later substages consume exactly this metadata: environment
//! mapping reads `path`/`env` (07.09), provenance reads `path` and
//! `secret` (07.13), and secret handling reads `secret` (07.21).
//! Loading, merging, and persistence are not part of this contract.

// The canonical `ValidationError` is defined by the
// independent `coconsole-validation` crate; with the
// `validation` feature on it is re-exported at this crate's
// root (and used by the `Config` trait below) so command
// input and other consumers validate through the same error
// type. Without the feature, this crate owns a minimal
// fallback with the identical API, keeping the trait
// signature stable with no validation dependency in the
// tree; the two definitions never coexist in one build.
#[cfg(feature = "validation")]
use coconsole_validation::ValidationError;

#[cfg(not(feature = "validation"))]
use std::fmt;

/// Validation failure for one field (fallback definition used
/// when the `validation` feature is off; see the module note
/// above). Carries the field name/path and the rule's
/// message — never the offending value. Mirrors the canonical
/// type in `coconsole-validation`, including its documented
/// manual-impl exception to the `thiserror` convention.
#[cfg(not(feature = "validation"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    field: String,
    message: String,
}

#[cfg(not(feature = "validation"))]
impl ValidationError {
    /// Builds a failure for `field` with the rule-provided
    /// `message` (never a field value).
    pub fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }

    /// The field (or canonical path) that failed.
    pub fn field(&self) -> &str {
        &self.field
    }

    /// The rule-provided failure message.
    pub fn message(&self) -> &str {
        &self.message
    }
}

#[cfg(not(feature = "validation"))]
impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.field.is_empty() {
            f.write_str(&self.message)
        } else {
            write!(f, "{}: {}", self.field, self.message)
        }
    }
}

#[cfg(not(feature = "validation"))]
impl std::error::Error for ValidationError {}

/// Declaration metadata for one leaf configuration field.
///
/// `path` is the canonical dotted path relative to the root struct
/// (for example `db.host`); nested structs flatten into it. `env`
/// is the exact environment variable name declared with
/// `#[config(env = ...)]`, when present. `secret` records the
/// orthogonal `#[secret]` classification. `has_default` records a
/// per-property `#[config(default = ...)]` declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldMetadata {
    /// Canonical dotted leaf path, relative to the root struct.
    pub path: String,
    /// Exact environment variable name override, when declared.
    pub env: Option<&'static str>,
    /// Whether the field is classified secret via `#[secret]`.
    pub secret: bool,
    /// Whether the field declares a `#[config(default = ...)]` value.
    pub has_default: bool,
}

/// Typed configuration declaration contract.
///
/// Implemented by derivation: `#[derive(Config)]` on a struct with
/// named fields generates this implementation from the field
/// attributes, so consumers write no manual component code. A
/// hand-written `Config` implementation beside the derive is a
/// duplicate implementation error, matching the facade's other
/// derives.
pub trait Config: Sized {
    /// Metadata for every leaf field, in declaration order, with
    /// nested structs flattened under their canonical prefix.
    fn field_metadata() -> Vec<FieldMetadata>;

    /// Runs the validators declared on this struct's fields (and,
    /// for `#[config(flatten)]` fields, the nested struct's own
    /// validators, with failures re-pathed under the prefix).
    ///
    /// The default implementation passes; the derive overrides it
    /// whenever the struct declares validators or flatten fields.
    fn validate(&self) -> Result<(), ValidationError> {
        let _ = self;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Config, FieldMetadata, ValidationError};

    struct Manual;

    impl Config for Manual {
        fn field_metadata() -> Vec<FieldMetadata> {
            vec![FieldMetadata {
                path: "manual.enabled".to_string(),
                env: Some("MANUAL_ENABLED"),
                secret: true,
                has_default: false,
            }]
        }
    }

    #[test]
    fn default_validate_passes_without_validators() {
        assert!(Manual.validate().is_ok());
    }

    #[test]
    fn validation_error_carries_field_and_message_without_value() {
        let error = ValidationError::new("db.port", "port must not be zero");
        assert_eq!(error.field(), "db.port");
        assert_eq!(error.message(), "port must not be zero");
        assert_eq!(error.to_string(), "db.port: port must not be zero");

        let unfielded = ValidationError::new("", "message only");
        assert_eq!(unfielded.to_string(), "message only");
    }

    #[test]
    fn validation_error_is_a_std_error_without_source() {
        fn assert_error<T: std::error::Error>() {}
        assert_error::<ValidationError>();
        let error = ValidationError::new("db.host", "bad host");
        assert!(std::error::Error::source(&error).is_none());
    }

    #[test]
    fn field_metadata_equality_covers_every_declared_property() {
        let base = FieldMetadata {
            path: "db.host".to_string(),
            env: None,
            secret: false,
            has_default: true,
        };
        assert_eq!(base.clone(), base);
        assert_ne!(
            base,
            FieldMetadata {
                secret: true,
                ..base.clone()
            }
        );
        assert_ne!(
            base,
            FieldMetadata {
                env: Some("DB_HOST"),
                ..base.clone()
            }
        );
    }
}
