use ::renamed_facade::command;

#[command]
fn conflicting(
    #[arg]
    #[flag]
    value: bool,
) {
}

#[command]
fn duplicate(#[arg] value: bool, #[arg] r#value: bool) {}

#[command]
fn deferred(#[arg(default = "value")] value: String) {}

fn main() {}
