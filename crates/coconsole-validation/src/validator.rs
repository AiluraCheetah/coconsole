//! Contract for custom validators.
//!
//! Generic rules cover bounds and lengths; anything else —
//! stateful checks, cross-value logic held in a struct,
//! domain rules — implements this trait once and is then
//! usable wherever the shared rules are: config fields today
//! (`#[validate(custom = …)]`), command input later. The
//! existing free-function escape hatch keeps working through
//! the blanket adapter below, so a plain `fn(&Value) ->
//! Result<(), E>` is a valid validator with no extra code.

use crate::error::ValidationError;

/// A custom validator for values of type `Value`.
///
/// Implementations receive the field name/path for diagnostics
/// and return the shared [`ValidationError`] — never the value
/// itself. Built-in rules never embed values; custom
/// implementations must not format the checked value into
/// their messages either (the blanket adapter copies `Display`
/// text verbatim). The trait
/// is object-safe per concrete `Value` (`dyn Validator<u16>`
/// works) for registries that need heterogeneous validators.
pub trait Validator<Value: ?Sized> {
    /// Validates `value` belonging to `field`.
    fn validate(&self, value: &Value, field: &str) -> Result<(), ValidationError>;
}

/// Blanket adapter: any `Fn(&Value) -> Result<(), E>` with a
/// displayable error is a validator. The closure/function error
/// becomes the message verbatim; the caller-supplied `field`
/// becomes the error's field. Adapters must therefore never
/// format the checked value into their error text.
impl<Value: ?Sized, E, F> Validator<Value> for F
where
    F: Fn(&Value) -> Result<(), E>,
    E: std::fmt::Display,
{
    fn validate(&self, value: &Value, field: &str) -> Result<(), ValidationError> {
        self(value).map_err(|error| ValidationError::new(field, error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::Validator;

    struct EvenPort;

    impl Validator<u16> for EvenPort {
        fn validate(&self, value: &u16, field: &str) -> Result<(), crate::error::ValidationError> {
            if value.is_multiple_of(2) {
                Ok(())
            } else {
                Err(crate::error::ValidationError::new(
                    field,
                    "port must be even",
                ))
            }
        }
    }

    #[test]
    fn custom_struct_validator_receives_value_and_field() {
        assert!(EvenPort.validate(&8080, "port").is_ok());
        let error = EvenPort.validate(&8081, "db.port").expect_err("odd port");
        assert_eq!(error.field(), "db.port");
        assert!(error.message().contains("even"), "{error}");
    }

    #[test]
    fn closure_validator_adapts_through_the_blanket_impl() {
        let nonzero = |value: &u16| -> Result<(), String> {
            if *value == 0 {
                Err("must not be zero".to_string())
            } else {
                Ok(())
            }
        };
        assert!(nonzero.validate(&1, "port").is_ok());
        let error = nonzero.validate(&0, "port").expect_err("zero rejected");
        assert_eq!(error.field(), "port");
        assert!(error.message().contains("zero"), "{error}");
    }

    #[test]
    fn function_validator_adapts_through_the_blanket_impl() {
        fn nonempty(value: &str) -> Result<(), &'static str> {
            if value.is_empty() {
                Err("must not be empty")
            } else {
                Ok(())
            }
        }
        assert!(nonempty.validate("x", "name").is_ok());
        let error = nonempty.validate("", "name").expect_err("empty rejected");
        assert_eq!(error.field(), "name");
        assert!(!error.to_string().contains("sensitive"), "{error}");
    }
}
