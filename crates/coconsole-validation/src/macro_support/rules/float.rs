//! `float` rule: decimal bounds, written
//! `#[validate(float(min = 0.5, max = 9.99))]`. State and
//! generation are inherited from the shared `BoundsState`
//! in `super`, via the `types::float` entry points.

use crate::macro_support::{BoundsState, Family, Rule, RuleState};

pub(crate) struct FloatRule;

impl Rule for FloatRule {
    fn options(&self) -> &'static [&'static str] {
        &["float"]
    }
    fn families(&self) -> &'static [Family] {
        &[Family::Numeric]
    }
    fn new_state(&self) -> Box<dyn RuleState> {
        Box::new(BoundsState::new("float", "float"))
    }
}
