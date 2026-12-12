use renamed_facade::{Args, command};

// The diagnostic identifies the second direct activation, not the generated companion module.
#[command]
#[command]
fn twice() {}

// Qualified activation through the consumer's Cargo dependency alias is detected.
#[command]
#[renamed_facade::command]
fn twice_qualified() {}

// Malformed command metadata should identify the unexpected token.
#[command(name "build")]
fn malformed_command() {}

// A malformed short-option marker keeps its source span and gives the syntax.
#[command]
fn malformed_flag(#[flag(short 'j')] jobs: u16) {}

// Field-specific diagnostics must not refer to a command parameter.
#[derive(Args)]
struct Mixed {
    #[arg]
    #[flag]
    value: u16,
}

// Unknown command option keys are rejected rather than silently ignored.
#[command(rename = "custom")]
fn named() {}

fn main() {}
