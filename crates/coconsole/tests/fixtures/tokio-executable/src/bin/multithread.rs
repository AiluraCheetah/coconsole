//! Standalone async root opted in to multithread execution on the draft
//! and driven by the public `run_tokio` entry (#201).

use std::process::ExitCode;

use coconsole::{Application, RegistrationError, command};
use tokio::runtime::Handle;

#[command]
async fn show() -> String {
    format!("{:?}\n", Handle::current().runtime_flavor())
}

fn main() -> Result<ExitCode, RegistrationError> {
    Ok(Application::new("fixture-tokio-multithread")
        .tokio_multithread()
        .root(show::COMMAND)?
        .run_tokio())
}
