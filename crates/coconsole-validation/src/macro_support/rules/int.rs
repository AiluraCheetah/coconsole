//! `int` rule: integer bounds, written
//! `#[validate(int(min = 1, max = 65535))]`. State and
//! generation are inherited from the shared `BoundsState`
//! in `super`, via the `types::int` entry points.

use crate::macro_support::{BoundsState, Family, Rule, RuleState};

pub(crate) struct IntRule;

impl Rule for IntRule {
    fn options(&self) -> &'static [&'static str] {
        &["int"]
    }
    fn families(&self) -> &'static [Family] {
        &[Family::Numeric]
    }
    fn new_state(&self) -> Box<dyn RuleState> {
        Box::new(BoundsState::new("int", "int"))
    }
}
