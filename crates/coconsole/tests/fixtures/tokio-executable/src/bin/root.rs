//! Standalone async root driven by the public `run_tokio` entry.

use std::process::ExitCode;

use coconsole::{Application, RegistrationError, command};
use tokio::runtime::Handle;

#[command]
async fn greet(#[arg] name: String) -> String {
    format!(
        "Hello, {name} on {:?}\n",
        Handle::current().runtime_flavor()
    )
}

fn main() -> Result<ExitCode, RegistrationError> {
    Ok(Application::new("fixture-tokio-root")
        .root(greet::COMMAND)?
        .run_tokio())
}
