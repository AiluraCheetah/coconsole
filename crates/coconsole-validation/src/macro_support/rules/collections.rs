//! `collections` rule: `Vec`/array lengths, written
//! `#[validate(collections(min_length = 1, max_length = 8))]`. State
//! and generation are inherited from the shared
//! `LengthState` in `super`, via the `types::collections` entry points.

use crate::macro_support::{Family, LengthState, Rule, RuleState};

pub(crate) struct CollectionsRule;

impl Rule for CollectionsRule {
    fn options(&self) -> &'static [&'static str] {
        &["collections"]
    }
    fn families(&self) -> &'static [Family] {
        &[Family::Collections]
    }
    fn new_state(&self) -> Box<dyn RuleState> {
        Box::new(LengthState::new("collections", "collections"))
    }
}
