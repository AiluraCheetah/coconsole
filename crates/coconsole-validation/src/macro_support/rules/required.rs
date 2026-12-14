//! `required` rule: the field (spelled `Option<T>`) must be
//! `Some`. State is the shared `FlagState` archetype; the
//! framework's `option_itself` hook scopes generation to the
//! field itself instead of the unwrapped inner value, so
//! `None` fails. Applicability is compiler inference
//! (garde `Required` is implemented for `Option` only).

use crate::macro_support::{Family, FlagState, Rule, RuleState};

pub(crate) struct RequiredRule;

impl Rule for RequiredRule {
    fn options(&self) -> &'static [&'static str] {
        &["required"]
    }
    fn families(&self) -> &'static [Family] {
        &[Family::Any]
    }
    fn new_state(&self) -> Box<dyn RuleState> {
        Box::new(FlagState::new("required", "check_required"))
    }
}
