use ::renamed_facade::command;
use std::process::ExitCode;

#[command]
fn plain_u32() -> u32 {
    42
}

#[command]
async fn async_u32() -> u32 {
    42
}

#[command]
fn wrong_error() -> Result<String, String> {
    Ok("x".to_string())
}

#[command]
fn nested_result() -> Result<Result<String, ::renamed_facade::CommandError>, ::renamed_facade::CommandError> {
    Ok(Ok("x".to_string()))
}

#[command]
fn plain_exit_code() -> ExitCode {
    ExitCode::from(3)
}

fn main() {}
