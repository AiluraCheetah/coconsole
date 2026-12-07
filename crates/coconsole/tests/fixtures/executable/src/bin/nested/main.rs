//! A supported application with explicitly registered nested groups.

use std::process::ExitCode;

use coconsole::{Application, Args, Commands, RegistrationError, command};

mod console;

#[derive(Args)]
struct BuildInputs {
    #[arg]
    target: String,
    #[flag(short = 'r')]
    release: bool,
}

#[command]
fn build(#[args] input: BuildInputs) -> String {
    let mode = if input.release { "release" } else { "debug" };
    format!("{}:{mode}\n", input.target)
}

#[command]
fn status() -> ExitCode {
    ExitCode::from(7)
}

fn main() -> Result<ExitCode, RegistrationError> {
    let commands = Commands::compose(console::register)?;
    Ok(Application::new("fixture-nested")
        .version(env!("CARGO_PKG_VERSION"))
        .commands(commands)
        .run())
}
