use coconsole_macro_probe::probe;

// Relative paths would resolve to one of these modules, not to Cargo's crate.
mod coconsole {
    mod __internal {}
}
mod renamed {
    mod __internal {}
}

// The same expansion must compile with either Cargo spelling despite local shadowing.
#[probe(check)]
fn handler() -> u8 {
    42
}

fn main() {
    assert_eq!(handler(), 42);
}
