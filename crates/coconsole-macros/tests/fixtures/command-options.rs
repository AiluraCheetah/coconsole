use ::renamed_facade::command;

#[command(name = "custom")]
fn named() {}

#[command]
fn input(#[args(prefix)] value: bool) {}

fn main() {}
