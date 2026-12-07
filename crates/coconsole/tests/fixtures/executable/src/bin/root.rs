//! A supported standalone command without a synthetic command name.

use std::process::ExitCode;

use coconsole::{Application, RegistrationError, command};

#[command]
fn sum_values(#[arg] left: u32, #[arg] right: u32) -> String {
    format!("{}\n", u64::from(left) + u64::from(right))
}

fn main() -> Result<ExitCode, RegistrationError> {
    Ok(Application::new("fixture-root")
        .version(env!("CARGO_PKG_VERSION"))
        .root(sum_values::COMMAND)?
        .run())
}
