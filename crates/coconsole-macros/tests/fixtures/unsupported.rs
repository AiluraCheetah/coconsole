use coconsole_macro_probe::probe;

// Reject only the unsupported option and point at its original name and value.
#[probe(check, rejected = "value")]
fn handler() {}

fn main() {}
