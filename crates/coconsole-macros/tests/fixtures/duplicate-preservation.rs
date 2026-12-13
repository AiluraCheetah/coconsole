use ::renamed_facade::__internal::{NativeValue, PreservedNative};
use ::renamed_facade::CommandOutput;

// A hand-written preservation implementation beside the derive
// duplicates the generated one (#63): the derive already emits it,
// so a derived type needs no hand-written glue — and must not
// carry any.
#[derive(CommandOutput)]
struct Duplicated;

impl std::fmt::Display for Duplicated {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("duplicated")
    }
}

impl NativeValue for Duplicated {
    fn preserved_value(self) -> PreservedNative {
        PreservedNative::Silent
    }
}

fn main() {}
