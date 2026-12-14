//! Float subtype: ordered bounds via garde `range`.

#[cfg(feature = "garde")]
use crate::error::ValidationError;

/// Fails when `value` is below `min`.
#[cfg(feature = "garde")]
pub fn check_min<T>(value: &T, min: &T, field: &str) -> Result<(), ValidationError>
where
    T: garde::rules::range::Bounds<Size = T> + Clone,
{
    garde::rules::range::apply(value, (Some(min.clone()), None))
        .map_err(|error| ValidationError::new(field, error.message()))
}

/// Fails when `value` is above `max`.
#[cfg(feature = "garde")]
pub fn check_max<T>(value: &T, max: &T, field: &str) -> Result<(), ValidationError>
where
    T: garde::rules::range::Bounds<Size = T> + Clone,
{
    garde::rules::range::apply(value, (None, Some(max.clone())))
        .map_err(|error| ValidationError::new(field, error.message()))
}

#[cfg(all(test, feature = "garde"))]
mod tests {
    use super::{check_max, check_min};

    #[test]
    fn float_checks_cover_decimals_and_pin_nan_semantics() {
        assert!(check_min(&1.5_f64, &0.5, "ratio").is_ok());
        assert!(check_max(&9.99_f64, &9.99, "ratio").is_ok());
        assert!(check_min(&-1.25_f32, &-2.5, "delta").is_ok());

        let above = check_max(&10.0_f64, &9.99, "ratio").expect_err("above max");
        assert_eq!(above.field(), "ratio");
        assert!(above.message().contains("greater than"), "{above}");

        // NaN comparisons are false, so ordered bounds pass NaN
        // today. Pinned semantics: refusing non-finite values is
        // a custom validator's job, not a bound's.
        assert!(check_min(&f64::NAN, &0.5, "ratio").is_ok());
        assert!(check_max(&f64::NAN, &9.99, "ratio").is_ok());
    }
}
