//! `string` rule: text lengths, written
//! `#[validate(string(min_length = 1, max_length = 8))]`,
//! plus the garde-native text rules (`ascii`,
//! `alphanumeric`, `ip`, `contains`, `prefix`, `suffix`).
//! State and generation are inherited from the shared
//! `LengthState`/`FlagState`/`PatternState` in `super`.

use crate::macro_support::{Family, FlagState, LengthState, PatternState, Rule, RuleState};

pub(crate) struct StringRule;

impl Rule for StringRule {
    fn options(&self) -> &'static [&'static str] {
        &["string"]
    }
    fn families(&self) -> &'static [Family] {
        &[Family::Text]
    }
    fn new_state(&self) -> Box<dyn RuleState> {
        Box::new(LengthState::new("string", "string"))
    }
}
macro_rules! flag_rule {
    ($name:ident, $id:literal, $target:literal) => {
        pub(crate) struct $name;

        impl Rule for $name {
            fn options(&self) -> &'static [&'static str] {
                &[$id]
            }
            fn families(&self) -> &'static [Family] {
                &[Family::Text]
            }
            fn new_state(&self) -> Box<dyn RuleState> {
                Box::new(FlagState::new($id, $target))
            }
        }
    };
}

macro_rules! pattern_rule {
    ($name:ident, $id:literal, $target:literal) => {
        pub(crate) struct $name;

        impl Rule for $name {
            fn options(&self) -> &'static [&'static str] {
                &[$id]
            }
            fn families(&self) -> &'static [Family] {
                &[Family::Text]
            }
            fn new_state(&self) -> Box<dyn RuleState> {
                Box::new(PatternState::new($id, $target))
            }
        }
    };
}

flag_rule!(AsciiRule, "ascii", "check_ascii");
flag_rule!(AlphanumericRule, "alphanumeric", "check_alphanumeric");
flag_rule!(IpRule, "ip", "check_ip");
flag_rule!(EmailRule, "email", "check_email");
flag_rule!(UrlRule, "url", "check_url");
flag_rule!(CreditCardRule, "credit_card", "check_credit_card");
flag_rule!(PhoneNumberRule, "phone_number", "check_phone_number");
pattern_rule!(ContainsRule, "contains", "check_contains");
pattern_rule!(PrefixRule, "prefix", "check_prefix");
pattern_rule!(SuffixRule, "suffix", "check_suffix");
pattern_rule!(PatternRule, "pattern", "check_pattern");
