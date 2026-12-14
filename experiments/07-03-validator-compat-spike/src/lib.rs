//! Compatibility probe: can `validator` 0.21.0 coexist with
//! coconsole's own derives on the same structs, and can its
//! errors be mapped to our single-error shape without leaking
//! values? See README.md for findings.

use validator::{Validate, ValidationError};

/// First error flattened to `(field, message)`, walking nested
/// error kinds. Message falls back to the error code.
pub fn first_error(errors: &validator::ValidationErrors) -> Option<(String, String)> {
    let mut found = Vec::new();
    collect(errors, "", &mut found);
    found.into_iter().next()
}

fn collect(errors: &validator::ValidationErrors, prefix: &str, out: &mut Vec<(String, String)>) {
    for (field, kind) in &errors.0 {
        let key = if prefix.is_empty() {
            field.to_string()
        } else {
            format!("{prefix}.{field}")
        };
        match kind {
            validator::ValidationErrorsKind::Field(errs) => {
                for error in errs {
                    out.push((
                        key.clone(),
                        error.message.as_deref().unwrap_or(&error.code).to_string(),
                    ));
                }
            }
            validator::ValidationErrorsKind::Struct(sub) => {
                collect(sub, &key, out);
            }
            validator::ValidationErrorsKind::List(list) => {
                for (index, sub) in list.iter() {
                    collect(sub, &format!("{key}[{index}]"), out);
                }
            }
        }
    }
}

fn validate_app(value: &App) -> Result<(), validator::ValidationErrors> {
    <App as Validate>::validate(value)
}

#[derive(::coconsole::Config, Validate)]
struct Db {
    #[validate(range(min = 1, max = 65535))]
    port: u16,
    #[validate(length(min = 1))]
    host: String,
}

#[derive(::coconsole::Config, Validate)]
struct App {
    #[config(flatten)]
    #[validate(nested)]
    db: Db,
    #[validate(length(min = 1))]
    name: String,
    #[validate(custom(function = "check_token"))]
    token: String,
}

fn check_token(value: &str) -> Result<(), ValidationError> {
    if value.len() >= 64 {
        Ok(())
    } else {
        Err(ValidationError::new("token_too_short"))
    }
}

fn app() -> App {
    App {
        db: Db {
            port: 5432,
            host: "localhost".to_string(),
        },
        name: "svc".to_string(),
        token: "x".repeat(64),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use coconsole_config::{Config as _, FieldMetadata};

    fn metadata() -> Vec<FieldMetadata> {
        App::field_metadata()
    }

    #[test]
    fn both_derives_coexist_and_metadata_is_unaffected() {
        let meta = metadata();
        let paths: Vec<&str> = meta.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["db.port", "db.host", "name", "token"]);
        assert!(validate_app(&app()).is_ok());
    }

    #[test]
    fn nested_range_failure_maps_with_port_key() {
        let mut value = app();
        value.db.port = 0;
        let errors = validate_app(&value).expect_err("port 0 must fail");
        eprintln!("NESTED_DEBUG={errors:?}");
        let (field, message) = first_error(&errors).expect("one mapped error");
        assert!(field.contains("port"), "field was {field}");
        assert!(!message.is_empty(), "message was empty");
        eprintln!("NESTED_KEYS={:?}", errors.0.keys().collect::<Vec<_>>());
        eprintln!("NESTED_DISPLAY={errors}");
    }

    #[test]
    fn mapped_message_redacts_secret_but_display_is_probed() {
        let mut value = app();
        value.token = "SENTINEL-SECRET-123".to_string();
        let errors = validate_app(&value).expect_err("short token must fail");
        let (field, message) = first_error(&errors).expect("one mapped error");
        assert_eq!(field, "token");
        assert!(
            !message.contains("SENTINEL"),
            "mapped message leaked the value: {message}"
        );
        eprintln!(
            "DISPLAY_CONTAINS_SENTINEL={}",
            errors.to_string().contains("SENTINEL")
        );
        eprintln!("DISPLAY={errors}");
    }
}
