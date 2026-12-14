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

#[cfg(all(test, feature = "garde"))]
mod tests {
    use super::check_matches;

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
}
