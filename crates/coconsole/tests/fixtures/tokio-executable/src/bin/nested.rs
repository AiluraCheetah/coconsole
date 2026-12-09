//! Explicitly registered async leaf driven by the public `run_tokio` entry.

use std::process::ExitCode;

use coconsole::{Application, Commands, RegistrationError, command};
use tokio::runtime::Handle;

#[command]
async fn show() -> String {
    format!("{:?}\n", Handle::current().runtime_flavor())
}

fn main() -> Result<ExitCode, RegistrationError> {
    let commands = Commands::compose(|commands| {
        commands.register(show::COMMAND);
    })?;
    Ok(Application::new("fixture-tokio-nested")
        .commands(commands)?
        .run_tokio())
}
