use ::renamed_facade::command;

// Reject custom command naming until the naming contract is implemented.
#[command(name = "custom")]
fn named() {}

// Reject group prefixes rather than silently changing effective CLI spellings.
#[command]
fn input(#[args(prefix)] value: bool) {}

fn main() {}
