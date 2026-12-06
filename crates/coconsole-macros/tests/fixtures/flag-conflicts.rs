use ::renamed_facade::command;

#[command]
fn duplicate_short(#[flag(short = 'j')] jobs: u16, #[flag(short = 'j')] join: bool) {}

#[command]
fn duplicate_long(#[flag] jobs: u16, #[flag] r#jobs: bool) {}

#[command]
fn two_chars(#[flag(short = "jj")] jobs: u16) {}

#[command]
fn punctuation(#[flag(short = '-')] jobs: u16) {}

#[command]
fn implicit(#[flag(short)] jobs: u16) {}

fn main() {}
