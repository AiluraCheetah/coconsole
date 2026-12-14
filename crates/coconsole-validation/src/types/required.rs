//! Cross-type rule: presence, via garde `required`.
//! Applies to `Option<T>` (garde's only `Required` impl):
//! `None` fails, `Some(_)` passes regardless of the inner
//! value — pair with the subtype rules to check both.

/// Fails when `value` is not set (`None`).
#[cfg(feature = "garde")]
pub fn check_required<T: garde::rules::required::Required>(
    value: &T,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::required::apply(value, ())
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

#[cfg(all(test, feature = "garde"))]
mod tests {
    use super::check_required;

    #[test]
    fn required_rejects_none_and_passes_some() {
        assert!(check_required(&Some(8080_u16), "port").is_ok());
        let error = check_required(&None::<u16>, "port").expect_err("None rejected");
        assert_eq!(error.field(), "port");
        assert!(error.message().contains("not set"), "{error}");
    }
}
