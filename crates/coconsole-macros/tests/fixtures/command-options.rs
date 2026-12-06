use ::renamed_facade::command;

#[command(name = "custom")]
fn named() {}

#[command]
fn input(#[arg] value: bool) {}

fn main() {}
