//! Cross-type rule: per-element validation, via garde
//! `inner`. Elements are addressed as `field[index]` in
//! failures, mirroring garde's indexed paths; the first
//! failure wins, like every other entry point here.

/// Fails with the first element failure of `validator` over
/// the elements of `value` (`Vec<T>`/arrays, garde
/// `Inner<U, Key = usize>`), re-pathed under `field[index]`.
#[cfg(feature = "garde")]
pub fn check_inner<T, U>(
    value: &T,
    validator: &dyn crate::validator::Validator<U>,
    field: &str,
) -> Result<(), crate::error::ValidationError>
where
    T: garde::rules::inner::Inner<U, Key = usize>,
{
    let mut failure: Option<crate::error::ValidationError> = None;
    value.validate_inner(|item, index| {
        if failure.is_none()
            && let Err(error) = validator.validate(item, &format!("{field}[{index}]"))
        {
            failure = Some(error);
        }
    });
    match failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

#[cfg(all(test, feature = "garde"))]
mod tests {
    use super::check_inner;
    use crate::error::ValidationError;

    struct Even;

    impl crate::validator::Validator<u16> for Even {
        fn validate(&self, value: &u16, field: &str) -> Result<(), ValidationError> {
            if value.is_multiple_of(2) {
                Ok(())
            } else {
                Err(ValidationError::new(field, "must be even"))
            }
        }
    }

    #[test]
    fn inner_validates_each_element_with_indexed_paths() {
        assert!(check_inner(&vec![2_u16, 4], &Even, "ports").is_ok());
        assert!(check_inner(&Vec::<u16>::new(), &Even, "ports").is_ok());
        assert!(check_inner(&[2_u16, 4], &Even, "ports").is_ok());

        let error = check_inner(&vec![2_u16, 3, 5], &Even, "ports").expect_err("odd element");
        assert_eq!(error.field(), "ports[1]");
        assert!(error.message().contains("even"), "{error}");
    }
}
