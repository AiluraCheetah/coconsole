use ::renamed_facade::{Args, command};

#[derive(Args)]
struct Options {
    #[flag(short = 'j')]
    jobs: u16,
}

#[command]
fn long(#[args] options: Options, #[flag] jobs: u32) {}

#[command]
fn short(#[flag(short = 'j')] join: bool, #[args] options: Options) {}

#[derive(Args)]
struct Tuple(#[arg] u16);

#[derive(Args)]
struct Unmarked {
    value: u16,
}

#[derive(Args)]
struct Nested {
    #[args]
    inner: Options,
}

fn main() {}
