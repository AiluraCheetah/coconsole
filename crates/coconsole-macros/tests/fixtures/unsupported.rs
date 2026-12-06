use coconsole_macro_probe::probe;

#[probe(check, rejected = "value")]
fn handler() {}

fn main() {}
