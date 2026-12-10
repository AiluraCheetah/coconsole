use ::renamed_facade::command;

// A parameter cannot be both positional and named; the later marker is diagnosed.
#[command]
fn conflicting(
    #[arg]
    #[flag]
    value: bool,
) {
}

// A raw identifier with the same effective positional name is still a duplicate.
#[command]
fn duplicate(#[arg] value: bool, #[arg] r#value: bool) {}

// Defaults are outside the bare required positional contract.
#[command]
fn deferred(#[arg(default = "value")] value: String) {}

fn main() {}
