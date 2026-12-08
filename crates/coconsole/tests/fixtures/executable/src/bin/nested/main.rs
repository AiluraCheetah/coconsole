//! A supported application with explicitly registered nested groups.

use std::{fs, process::ExitCode};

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

type Status = ExitCode;

// Annotated spelling is replaced at registration; explicit alias remains.
#[command(name = "show-status", aliases = ["st"])]
fn status() -> Status {
    ExitCode::from(7)
}

// An unsupported return must be rejected before any handler side effects.
#[command]
fn unsupported(#[arg] marker: String) -> u64 {
    println!("handler ran");
    fs::write(marker, "handler ran").expect("write handler sentinel");
    7
}

fn main() -> Result<ExitCode, RegistrationError> {
    let commands = Commands::compose(console::register)?;
    Ok(Application::new("fixture-nested")
        .version(env!("CARGO_PKG_VERSION"))
        .commands(commands)?
        .run())
}
