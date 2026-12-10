use ::renamed_facade::__internal::{CommandError, DerivedArgs, FlagInput, PublicInput};
use ::renamed_facade::command;

struct Handwritten;

// A handwritten `DerivedArgs` implementation cannot provide argument-group metadata; the derive is required.
impl DerivedArgs for Handwritten {
    const INPUTS: &'static [PublicInput<'static>] = &[];

    fn __bind<'a>(
        _: &mut impl Iterator<Item = &'a str>,
        _: &mut impl FnMut(&str) -> Option<FlagInput<'a>>,
    ) -> Result<Self, CommandError> {
        Ok(Self)
    }
}

#[command]
fn manual(#[args] group: Handwritten) {}

fn main() {}
