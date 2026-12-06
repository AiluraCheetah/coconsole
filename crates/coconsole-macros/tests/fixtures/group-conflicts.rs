use ::renamed_facade::{Args, command};

// This group contributes --jobs and -j to its enclosing command scope.
#[derive(Args)]
struct Options {
    #[flag(short = 'j')]
    jobs: u16,
}

// A later direct option collides with the group's long name; diagnose the direct declaration.
#[command]
fn long(#[args] options: Options, #[flag] jobs: u32) {}

// A later group collides with a direct short option; diagnose the group parameter.
#[command]
fn short(#[flag(short = 'j')] join: bool, #[args] options: Options) {}

// A tuple struct cannot provide the named fields required by Args.
#[derive(Args)]
struct Tuple(#[arg] u16);

// An unmarked field must not become a CLI input or injected service implicitly.
#[derive(Args)]
struct Unmarked {
    value: u16,
}

// Reject a group inside another group; only one explicit level is supported.
#[derive(Args)]
struct Nested {
    #[args]
    inner: Options,
}

fn main() {}
