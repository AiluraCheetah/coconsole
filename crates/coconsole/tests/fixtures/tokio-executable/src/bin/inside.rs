//! Calling `run_tokio` from inside an existing runtime must refuse without
//! polling the handler or printing its result.

use std::process::ExitCode;

use coconsole::{Application, RegistrationError, command};

#[command]
async fn greet() -> String {
    "handler ran\n".to_owned()
}

fn main() -> Result<ExitCode, RegistrationError> {
    let app = Application::new("fixture-tokio-inside").root(greet::COMMAND)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("build outer runtime");
    Ok(runtime.block_on(async move { app.run_tokio() }))
}
