use ::renamed_facade::command;

// Reject unknown keys rather than silently ignoring a naming declaration.
#[command(rename = "custom")]
fn named() {}

// Reject group prefixes rather than silently changing effective CLI spellings.
#[command]
fn input(#[args(prefix)] value: bool) {}

fn main() {}
