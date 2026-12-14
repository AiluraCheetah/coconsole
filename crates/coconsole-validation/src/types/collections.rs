//! Collections subtype: `Vec<T>` and arrays measure items,
//! through garde's `simple` length mode.

/// Fails when the item count of `value` is below `min`.
#[cfg(feature = "garde")]
pub fn check_min_length<T: garde::rules::length::simple::Simple>(
    value: &T,
    min: usize,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::length::simple::apply(value, (min, usize::MAX))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when the item count of `value` is above `max`.
#[cfg(feature = "garde")]
pub fn check_max_length<T: garde::rules::length::simple::Simple>(
    value: &T,
    max: usize,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::length::simple::apply(value, (0, max))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

#[cfg(all(test, feature = "garde"))]
mod tests {
    use super::{check_max_length, check_min_length};

    #[test]
    fn collections_measure_items() {
        assert!(check_min_length(&vec![1, 2, 3], 3, "tags").is_ok());
        assert!(check_max_length(&vec![1, 2, 3], 3, "tags").is_ok());
        assert!(check_min_length(&[0_u8; 4], 5, "bytes").is_err());

        type TagList = Vec<String>;
        assert!(check_min_length(&TagList::new(), 1, "tags").is_err());
    }
}
