use ::renamed_facade::command;

#[command(name = "custom")]
fn named() {}

#[command]
fn input(#[flag] value: bool) {}

fn main() {}
