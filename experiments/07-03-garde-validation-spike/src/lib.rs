//! Timeboxed spike: can `garde` (0.23.0, no `derive` feature)
//! serve as the rule engine under our own hypothetical
//! `#[validate(...)]` macro, so the macro generates manual
//! `Validate` impls calling garde rules and maps the first
//! `Report` entry to our single-error shape?
//!
//! Questions under test (see README.md):
//! 1. Rule `apply` functions usable without garde's derive.
//! 2. Nested paths (`db.port`) built manually like generated code.
//! 3. `Report` -> first-error mapping (field path + message).
//! 4. Redaction: a sentinel secret never appears in errors.
//! 5. Length semantics: `chars` mode (scalars) vs `simple` (bytes).
//! 6. Dependency tree with `default-features = false`.
//! 7. MSRV: declared `rust-version` of garde (1.87) vs our 1.91 gate.

use garde::{Path, Report, Validate};

/// First-error shape equivalent to `coconsole_validation::ValidationError`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstError {
    pub field: String,
    pub message: String,
}

/// Maps a report to the first error, in report order.
pub fn first_error(report: &Report) -> Option<FirstError> {
    report.iter().next().map(|(path, error)| FirstError {
        field: path.to_string(),
        message: error.message().to_string(),
    })
}

/// Runs manual validation and keeps only the first error,
/// matching the single-error contract our derives generate.
pub fn validate_first<T: Validate<Context = ()>>(value: &T) -> Result<(), FirstError> {
    let mut report = Report::new();
    let mut root = || Path::empty();
    value.validate_into(&(), &mut root, &mut report);
    match first_error(&report) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

pub struct Db {
    pub host: String,
    pub port: u16,
}

impl Validate for Db {
    type Context = ();

    fn validate_into(
        &self,
        _ctx: &Self::Context,
        parent: &mut dyn FnMut() -> Path,
        report: &mut Report,
    ) {
        if let Err(error) = garde::rules::length::chars::apply(&self.host, (1, usize::MAX)) {
            report.append(parent().join("host"), error);
        }
        if let Err(error) = garde::rules::range::apply(&self.port, (Some(1), Some(65535))) {
            report.append(parent().join("port"), error);
        }
    }
}

pub struct App {
    pub db: Db,
    pub name: String,
    pub token: String,
}

impl Validate for App {
    type Context = ();

    fn validate_into(
        &self,
        ctx: &Self::Context,
        parent: &mut dyn FnMut() -> Path,
        report: &mut Report,
    ) {
        self.db
            .validate_into(ctx, &mut || parent().join("db"), report);
        if let Err(error) = garde::rules::length::chars::apply(&self.name, (1, usize::MAX)) {
            report.append(parent().join("name"), error);
        }
        if let Err(error) = garde::rules::length::chars::apply(&self.token, (64, usize::MAX)) {
            report.append(parent().join("token"), error);
        }
    }
}

#[cfg(test)]
fn app() -> App {
    App {
        db: Db {
            host: "localhost".to_string(),
            port: 5432,
        },
        name: "svc".to_string(),
        token: "x".repeat(64),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_app_passes() {
        assert!(validate_first(&app()).is_ok());
    }

    #[test]
    fn nested_failure_maps_to_canonical_path() {
        let mut value = app();
        value.db.port = 0;
        let error = validate_first(&value).expect_err("port 0 must fail");
        assert_eq!(error.field, "db.port");
        assert!(!error.message.is_empty(), "{error:?}");
    }

    #[test]
    fn secret_value_never_appears_in_errors() {
        let mut value = app();
        value.token = "SENTINEL-SECRET-123".to_string();
        let error = validate_first(&value).expect_err("short token must fail");
        assert_eq!(error.field, "token");
        assert!(
            !error.message.contains("SENTINEL"),
            "message leaked the value: {error:?}"
        );

        let mut report = Report::new();
        let mut root = || Path::empty();
        value.validate_into(&(), &mut root, &mut report);
        let rendered = report.to_string();
        assert!(
            !rendered.contains("SENTINEL"),
            "report display leaked the value: {rendered}"
        );
    }

    #[test]
    fn chars_mode_counts_scalars_simple_counts_bytes() {
        // "héllo": 5 chars, 6 bytes.
        let value = String::from("héllo");
        assert!(garde::rules::length::chars::apply(&value, (6, usize::MAX)).is_err());
        assert!(garde::rules::length::simple::apply(&value, (6, usize::MAX)).is_ok());
        assert!(garde::rules::length::chars::apply(&value, (5, usize::MAX)).is_ok());
    }

    #[test]
    fn float_range_probe() {
        // garde docs promise Bounds for primitive integers; this
        // probes float support for our decimal fields.
        assert!(garde::rules::range::apply(&1.5_f64, (Some(0.5), Some(9.99))).is_ok());
    }

    #[test]
    fn custom_error_manual_path() {
        // Manual rule failure without any garde rule fn: the
        // shape our macro would generate for custom validators.
        let mut report = Report::new();
        report.append(Path::new("db").join("port"), garde::Error::new("custom"));
        let error = first_error(&report).expect("one error");
        assert_eq!(error.field, "db.port");
        assert_eq!(error.message, "custom");
    }
}
