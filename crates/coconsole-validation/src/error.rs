//! The shared validation failure type.

use std::fmt;

/// A validation failure for one field.
///
/// Carries the field name/path and the rule's message. Built-in
/// rules never include the offending value, so secret-classified
/// values stay redacted; custom validators are responsible for
/// the same discipline in their own messages — the blanket
/// `Validator` adapter copies a custom error's `Display` text
/// verbatim, so a validator that formats the value it checked
/// defeats the guarantee.
///
/// The manual `Display`/`Error` implementations are a
/// documented exception to the workspace `thiserror`
/// convention: an empty field renders the message alone (a
/// derived format string cannot express that condition), and
/// the error deliberately carries no source chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    field: String,
    message: String,
}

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

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.field.is_empty() {
            f.write_str(&self.message)
        } else {
            write!(f, "{}: {}", self.field, self.message)
        }
    }
}

impl std::error::Error for ValidationError {}

#[cfg(test)]
mod tests {
    use super::ValidationError;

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
}
