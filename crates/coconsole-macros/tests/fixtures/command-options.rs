use ::renamed_facade::command;

// Unknown command option keys are rejected rather than silently ignored.
#[command(rename = "custom")]
fn named() {}

// Group prefixes are rejected instead of silently changing effective CLI spellings.
#[command]
fn input(#[args(prefix)] value: bool) {}

fn main() {}
