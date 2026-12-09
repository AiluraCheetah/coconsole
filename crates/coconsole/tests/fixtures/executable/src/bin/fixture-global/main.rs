//! A public application declaring one typed global group without manual wiring.

use std::process::ExitCode;

use coconsole::{Application, Args, Commands, RegistrationError, command};

mod console;

#[derive(Args)]
struct GlobalFlags {
    #[flag(short = 'v', aliases = ["loud"])]
    verbose: bool,
    #[flag]
    jobs: u16,
}

type ApplicationFlags = GlobalFlags;

#[command]
fn inspect(
    #[arg] target: String,
    #[globals] flags: ApplicationFlags,
    #[flag] detail: bool,
) -> String {
    format!("{target}:{}:{}:{detail}\n", flags.verbose, flags.jobs)
}

#[derive(Args)]
struct OtherFlags {
    #[flag]
    force: bool,
}

#[command]
fn mismatch(#[globals] flags: OtherFlags) {
    panic!("mismatched global group reached handler: {}", flags.force);
}

#[command]
fn plain() -> String {
    // No trailing newline: the framework terminates native String returns.
    "plain".to_owned()
}

fn main() -> Result<ExitCode, RegistrationError> {
    Ok(Application::new("fixture-global")
        .version(env!("CARGO_PKG_VERSION"))
        .commands(Commands::compose(console::register)?)?
        .run())
}
