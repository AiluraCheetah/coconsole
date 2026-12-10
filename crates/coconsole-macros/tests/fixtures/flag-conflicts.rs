use ::renamed_facade::command;

// Different long names cannot share a short spelling; the second short literal is identified.
#[command]
fn duplicate_short(#[flag(short = 'j')] jobs: u16, #[flag(short = 'j')] join: bool) {}

// A raw identifier does not establish a different effective long spelling.
#[command]
fn duplicate_long(#[flag] jobs: u16, #[flag] r#jobs: bool) {}

// A multi-character string is not a supported short spelling.
#[command]
fn two_chars(#[flag(short = "jj")] jobs: u16) {}

// A character literal is still invalid if it is not an ASCII letter or digit.
#[command]
fn punctuation(#[flag(short = '-')] jobs: u16) {}

// A bare short marker cannot choose a short spelling implicitly.
#[command]
fn implicit(#[flag(short)] jobs: u16) {}

fn main() {}
