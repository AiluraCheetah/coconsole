use ::renamed_facade::command;

// A raw identifier with the same effective positional name is still a duplicate.
#[command]
fn duplicate(#[arg] value: bool, #[arg] r#value: bool) {}

fn main() {}
