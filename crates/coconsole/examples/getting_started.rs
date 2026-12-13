//! Getting-started example: one synchronous coconsole application.
//!
//! This is the application a new adopter copies as a starting point.
//! It uses only the public facade API and demonstrates application
//! bootstrap, composed subcommands, one JSON machine output, and one
//! error path with its documented exit code.
//!
//! Run it from the workspace root:
//!
//! ```text
//! cargo run -p coconsole --features json --example getting_started -- greet world
//! cargo run -p coconsole --features json --example getting_started -- --json status
//! cargo run -p coconsole --features json --example getting_started -- task add ""
//! ```
//!
//! Expected behaviour:
//!
//! - `greet world` prints `hello, world` and exits 0.
//! - `--json status` prints `{"running":true,"version":"0.1.0"}` on
//!   stdout and exits 0; without `--json`, `status` prints the text
//!   rendering instead.
//! - `task add ""` prints `task title must not be empty` on stderr
//!   and exits 2 (`CommandError::invalid_usage`); with `--json` the
//!   same failure is one machine error document carrying
//!   `"exit_code":2`.
//!
//! In your own crate, enable the facade `json` feature and add serde
//! with its derive feature:
//!
//! ```toml
//! coconsole = { git = "https://github.com/ailuracollective/coconsole", rev = "<full-commit-sha>", features = ["json"] }
//! serde = { version = "1", features = ["derive"] }
//! ```
//!
//! The `json` feature is also what makes the example target build in
//! this repository (`required-features` in `crates/coconsole/Cargo.toml`).

use std::fmt;
use std::process::ExitCode;

use coconsole::{
    Application, CommandApplication, CommandError, CommandOutput, Commands, RegistrationError,
    command,
};

/// In-package examples compile as part of the facade package, so the
/// macros resolve the facade as this crate and generated
/// `crate::__internal` paths land here. External consumers do not
/// need this re-export: the same code without it was verified in a
/// standalone crate depending on the facade by path.
pub use coconsole::__internal;

/// JSON-capable structured output.
///
/// `#[derive(CommandOutput)]` generates the text rendering (from
/// `Display`) and the handler-return preservation; the
/// `#[coconsole(json)]` helper opts into JSON capability, and the
/// serde derive supplies the `Serialize` implementation the JSON
/// payload is rendered from. No hand-written glue is needed.
#[derive(CommandOutput, serde::Serialize)]
#[coconsole(json)]
struct Status {
    running: bool,
    version: &'static str,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "running: {}, version: {}", self.running, self.version)
    }
}

#[command]
fn greet(
    #[arg] name: String,
    #[flag(short = 's', help = "Uppercase the greeting")] shout: bool,
) -> String {
    if shout {
        format!("HELLO, {}", name.to_uppercase())
    } else {
        format!("hello, {name}")
    }
}

#[command]
fn status() -> Status {
    Status {
        running: true,
        version: "0.1.0",
    }
}

#[command]
fn add(#[arg] title: String) -> Result<String, CommandError> {
    if title.trim().is_empty() {
        return Err(CommandError::invalid_usage("task title must not be empty"));
    }
    Ok(format!("added task: {title}"))
}

#[command]
fn list() -> String {
    "tasks:\n1. write the example\n2. run the example".to_string()
}

/// Composes the application: two top-level commands plus a `task`
/// group with its own subcommands.
fn build_app() -> Result<CommandApplication, RegistrationError> {
    let commands = Commands::compose(|commands| {
        commands.register(greet::COMMAND);
        commands.register(status::COMMAND);
        commands.group("task", |commands| {
            commands.register(add::COMMAND);
            commands.register(list::COMMAND);
        });
    })?;
    Application::new("getting-started")
        .version("0.1.0")
        .commands(commands)
}

fn main() -> ExitCode {
    build_app()
        .expect("the getting-started example composition is static")
        .run()
}
