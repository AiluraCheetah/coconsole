//! String subtype: text lengths via garde `chars` mode
//! (Unicode scalars, never bytes) and garde-native text
//! rules (`ascii`, `alphanumeric`, `ip`, `contains`,
//! `prefix`, `suffix`).

/// Fails when the character count of `value` is below `min`.
#[cfg(feature = "garde")]
pub fn check_min_length<T: garde::rules::length::chars::Chars>(
    value: &T,
    min: usize,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::length::chars::apply(value, (min, usize::MAX))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when the character count of `value` is above `max`.
#[cfg(feature = "garde")]
pub fn check_max_length<T: garde::rules::length::chars::Chars>(
    value: &T,
    max: usize,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::length::chars::apply(value, (0, max))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when `value` contains non-ASCII characters.
#[cfg(feature = "garde")]
pub fn check_ascii<T: garde::rules::ascii::Ascii>(
    value: &T,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::ascii::apply(value, ())
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when `value` contains non-alphanumeric characters.
#[cfg(feature = "garde")]
pub fn check_alphanumeric<T: garde::rules::alphanumeric::Alphanumeric>(
    value: &T,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::alphanumeric::apply(value, ())
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when `value` is not an IP address (v4 or v6).
#[cfg(feature = "garde")]
pub fn check_ip<T: garde::rules::ip::Ip>(
    value: &T,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::ip::apply(value, (garde::rules::ip::IpKind::Any,))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when `value` does not contain `pattern`.
#[cfg(feature = "garde")]
pub fn check_contains<T: garde::rules::contains::Contains>(
    value: &T,
    pattern: &str,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::contains::apply(value, (pattern,))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when `value` does not start with `pattern`.
#[cfg(feature = "garde")]
pub fn check_prefix<T: garde::rules::prefix::Prefix>(
    value: &T,
    pattern: &str,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::prefix::apply(value, (pattern,))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when `value` does not end with `pattern`.
#[cfg(feature = "garde")]
pub fn check_suffix<T: garde::rules::suffix::Suffix>(
    value: &T,
    pattern: &str,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::suffix::apply(value, (pattern,))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when the byte count of `value` is below `min`.
#[cfg(feature = "garde")]
pub fn check_min_length_bytes<T: garde::rules::length::bytes::Bytes>(
    value: &T,
    min: usize,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::length::bytes::apply(value, (min, usize::MAX))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when the byte count of `value` is above `max`.
#[cfg(feature = "garde")]
pub fn check_max_length_bytes<T: garde::rules::length::bytes::Bytes>(
    value: &T,
    max: usize,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::length::bytes::apply(value, (0, max))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when the UTF-16 code-unit count of `value` is below `min`.
#[cfg(feature = "garde")]
pub fn check_min_length_utf16<T: garde::rules::length::utf16::Utf16CodeUnits>(
    value: &T,
    min: usize,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::length::utf16::apply(value, (min, usize::MAX))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when the UTF-16 code-unit count of `value` is above `max`.
#[cfg(feature = "garde")]
pub fn check_max_length_utf16<T: garde::rules::length::utf16::Utf16CodeUnits>(
    value: &T,
    max: usize,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::length::utf16::apply(value, (0, max))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when the grapheme-cluster count of `value` is below `min`.
/// Requires the `unicode` feature (garde `unicode-segmentation`).
#[cfg(all(feature = "garde", feature = "unicode"))]
pub fn check_min_length_graphemes<T: garde::rules::length::graphemes::Graphemes>(
    value: &T,
    min: usize,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::length::graphemes::apply(value, (min, usize::MAX))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when the grapheme-cluster count of `value` is above `max`.
/// Requires the `unicode` feature (garde `unicode-segmentation`).
#[cfg(all(feature = "garde", feature = "unicode"))]
pub fn check_max_length_graphemes<T: garde::rules::length::graphemes::Graphemes>(
    value: &T,
    max: usize,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::length::graphemes::apply(value, (0, max))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when `value` is not an email address. Requires the
/// `email` feature (garde `regex`).
#[cfg(all(feature = "garde", feature = "email"))]
pub fn check_email<T: garde::rules::email::Email>(
    value: &T,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::email::apply(value, ())
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when `value` is not a URL. Requires the `url` feature.
#[cfg(all(feature = "garde", feature = "url"))]
pub fn check_url<T: garde::rules::url::Url>(
    value: &T,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::url::apply(value, ())
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when `value` is not a credit card number. Requires the
/// `credit-card` feature.
#[cfg(all(feature = "garde", feature = "credit-card"))]
pub fn check_credit_card<T: garde::rules::credit_card::CreditCard>(
    value: &T,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::credit_card::apply(value, ())
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when `value` is not a valid phone number. Requires the
/// `phone-number` feature.
#[cfg(all(feature = "garde", feature = "phone-number"))]
pub fn check_phone_number<T: garde::rules::phone_number::PhoneNumber>(
    value: &T,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    garde::rules::phone_number::apply(value, ())
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

/// Fails when `value` does not match the regular expression
/// `pattern`. Requires the `pattern` feature. The pattern is
/// compiled per call (garde evaluates `Matcher` expressions
/// the same way); an invalid pattern is a validation failure
/// naming only the declared pattern problem, never the value.
#[cfg(all(feature = "garde", feature = "pattern"))]
pub fn check_pattern<T: garde::rules::pattern::Pattern>(
    value: &T,
    pattern: &str,
    field: &str,
) -> Result<(), crate::error::ValidationError> {
    let compiled = regex::Regex::new(pattern).map_err(|_error| {
        crate::error::ValidationError::new(field, "pattern is not a valid regular expression")
    })?;
    garde::rules::pattern::apply(value, (&compiled,))
        .map_err(|error| crate::error::ValidationError::new(field, error.message()))
}

#[cfg(all(test, feature = "garde"))]
mod tests {
    use super::{
        check_alphanumeric, check_ascii, check_contains, check_ip, check_max_length,
        check_min_length, check_prefix, check_suffix,
    };

    #[test]
    fn text_length_checks_count_chars() {
        assert!(check_min_length(&String::from("héllo"), 5, "name").is_ok());
        assert!(check_max_length(&String::from("héllo"), 5, "name").is_ok());
        let error =
            check_max_length(&String::from("héllo!"), 5, "name").expect_err("above max_length");
        assert_eq!(error.field(), "name");
    }

    #[test]
    fn text_rules_delegate_to_garde() {
        assert!(check_ascii(&String::from("abc-1"), "code").is_ok());
        assert!(check_ascii(&String::from("héllo"), "code").is_err());
        assert!(check_alphanumeric(&String::from("abc123"), "code").is_ok());
        assert!(check_alphanumeric(&String::from("a-b"), "code").is_err());
        assert!(check_ip(&String::from("127.0.0.1"), "addr").is_ok());
        assert!(check_ip(&String::from("999.1.1.1"), "addr").is_err());
        assert!(check_contains(&String::from("a-b"), "-", "slug").is_ok());
        assert!(check_contains(&String::from("ab"), "-", "slug").is_err());
        assert!(check_prefix(&String::from("pre-x"), "pre-", "slug").is_ok());
        assert!(check_suffix(&String::from("x-post"), "-post", "slug").is_ok());
    }
}

#[cfg(all(test, feature = "garde"))]
mod length_mode_tests {
    use super::{
        check_max_length_bytes, check_max_length_utf16, check_min_length_bytes,
        check_min_length_utf16,
    };

    #[test]
    fn bytes_mode_counts_bytes_not_chars() {
        // "héllo" is 5 chars but 6 bytes (é is 2 bytes in UTF-8).
        assert!(check_min_length_bytes(&String::from("héllo"), 6, "name").is_ok());
        assert!(check_max_length_bytes(&String::from("héllo"), 5, "name").is_err());
    }

    #[test]
    fn utf16_mode_counts_code_units_not_chars() {
        // U+1F600 is 1 char but 2 UTF-16 code units.
        let emoji = String::from("\u{1F600}");
        assert!(check_min_length_utf16(&emoji, 2, "icon").is_ok());
        assert!(check_max_length_utf16(&emoji, 1, "icon").is_err());
    }
}

#[cfg(all(test, feature = "garde", feature = "unicode"))]
mod grapheme_tests {
    use super::{check_max_length_graphemes, check_min_length_graphemes};

    #[test]
    fn grapheme_mode_counts_clusters_not_chars() {
        // "e" + combining acute accent: 2 chars, 1 grapheme cluster.
        let composed = String::from("e\u{301}");
        assert!(check_min_length_graphemes(&composed, 1, "name").is_ok());
        assert!(check_max_length_graphemes(&composed, 1, "name").is_ok());
        assert!(check_max_length_graphemes(&composed, 0, "name").is_err());
    }
}

#[cfg(all(test, feature = "garde", feature = "email"))]
mod email_tests {
    use super::check_email;

    #[test]
    fn email_delegates_to_garde() {
        assert!(check_email(&String::from("user@example.com"), "contact").is_ok());
        assert!(check_email(&String::from("not-an-email"), "contact").is_err());
    }
}

#[cfg(all(test, feature = "garde", feature = "url"))]
mod url_tests {
    use super::check_url;

    #[test]
    fn url_delegates_to_garde() {
        assert!(check_url(&String::from("https://example.com/path"), "link").is_ok());
        assert!(check_url(&String::from("not a url"), "link").is_err());
    }
}

#[cfg(all(test, feature = "garde", feature = "credit-card"))]
mod credit_card_tests {
    use super::check_credit_card;

    #[test]
    fn credit_card_delegates_to_garde() {
        assert!(check_credit_card(&String::from("4111111111111111"), "card").is_ok());
        assert!(check_credit_card(&String::from("1234"), "card").is_err());
    }
}

#[cfg(all(test, feature = "garde", feature = "phone-number"))]
mod phone_number_tests {
    use super::check_phone_number;

    #[test]
    fn phone_number_delegates_to_garde() {
        assert!(check_phone_number(&String::from("+14155552671"), "phone").is_ok());
        assert!(check_phone_number(&String::from("not-a-number"), "phone").is_err());
    }
}

#[cfg(all(test, feature = "garde", feature = "pattern"))]
mod pattern_tests {
    use super::check_pattern;

    #[test]
    fn pattern_delegates_to_garde() {
        assert!(check_pattern(&String::from("abc-123"), r"^\w+-\d+$", "slug").is_ok());
        assert!(check_pattern(&String::from("abc"), r"^\w+-\d+$", "slug").is_err());
        let invalid = check_pattern(&String::from("abc"), "([", "slug").expect_err("bad regex");
        assert_eq!(invalid.field(), "slug");
        assert!(!invalid.message().contains("abc"), "{invalid}");
    }
}
