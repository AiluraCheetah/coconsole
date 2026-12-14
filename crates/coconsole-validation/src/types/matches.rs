//! Cross-type rule: equality with a sibling value, via
//! garde `matches`. The failure message names the other
//! field only — neither value is ever rendered, so
//! secret-classified fields stay redacted.

/// Fails when `value` does not match `other_value`, the value
/// of the sibling field named `other_field`.
#[cfg(feature = "garde")]
pub fn check_matches<T, O>(
    value: &T,
    other_field: &str,
    other_value: &O,
    field: &str,
) -> Result<(), crate::error::ValidationError>
where
    T: garde::rules::matches::Matches<O>,
{
    garde::rules::matches::apply(value, (other_field, other_value))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Like [`check_matches`], but the sibling is optional: a
/// present sibling compares normally, an absent one is a
/// mismatch (the message names the sibling field only).
/// Generated `matches` checks for `Option` siblings route
/// here so both operands stay the same shape.
#[cfg(feature = "garde")]
pub fn check_matches_option<T, O>(
    value: &T,
    other_field: &str,
    other_value: Option<&O>,
    field: &str,
) -> Result<(), crate::error::ValidationError>
where
    T: garde::rules::matches::Matches<O>,
{
    match other_value {
        Some(other) => check_matches(value, other_field, other, field),
        None => Err(crate::error::ValidationError::new(
            field,
            format!("does not match {other_field} field"),
        )),
    }
}

#[cfg(all(test, feature = "garde"))]
mod tests {
    use super::{check_matches, check_matches_option};

    #[test]
    fn matches_compares_against_the_sibling_value() {
        assert!(
            check_matches(
                &String::from("s3cret"),
                "password",
                &String::from("s3cret"),
                "confirm"
            )
            .is_ok()
        );
        let error = check_matches(
            &String::from("s3cret"),
            "password",
            &String::from("different"),
            "confirm",
        )
        .expect_err("mismatch rejected");
        assert_eq!(error.field(), "confirm");
        assert!(error.message().contains("password"), "{error}");
        assert!(!error.to_string().contains("s3cret"), "{error}");
        assert!(!error.to_string().contains("different"), "{error}");
    }

    #[test]
    fn matches_option_compares_some_and_rejects_none() {
        let password = Some(String::from("s3cret"));
        assert!(
            check_matches_option(
                &String::from("s3cret"),
                "password",
                password.as_ref(),
                "confirm",
            )
            .is_ok()
        );
        let mismatch = check_matches_option(
            &String::from("nope"),
            "password",
            password.as_ref(),
            "confirm",
        )
        .expect_err("mismatch rejected");
        assert_eq!(mismatch.field(), "confirm");

        let absent = check_matches_option(
            &String::from("s3cret"),
            "password",
            None::<&String>,
            "confirm",
        )
        .expect_err("absent sibling cannot match a present value");
        assert_eq!(absent.field(), "confirm");
        assert!(
            absent.message().contains("does not match password field"),
            "{absent}"
        );
        assert!(!absent.to_string().contains("s3cret"), "{absent}");
    }
}
