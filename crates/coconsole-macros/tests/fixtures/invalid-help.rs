use ::renamed_facade::command;

#[command]
fn bad_arg_value(#[arg(help = 42)] name: String) {}

#[command]
fn bad_arg_option(#[arg(short = 'x')] name: String) {}

#[command]
fn bad_flag_duplicate(#[flag(help = "one", help = "two")] shout: bool) {}

#[command]
fn bad_flag_value(#[flag(help = 42)] shout: bool) {}

fn main() {}
