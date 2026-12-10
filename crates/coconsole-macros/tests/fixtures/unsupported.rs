use coconsole_macro_probe::probe;

// The unsupported option alone is rejected at its original name and value.
#[probe(check, rejected = "value")]
fn handler() {}

fn main() {}
