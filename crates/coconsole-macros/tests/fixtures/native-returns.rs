use ::renamed_facade::__internal::{NativeValue, PreservedNative};
use ::renamed_facade::{CommandError, command};
use std::process::ExitCode;

pub struct Count(u32);

impl NativeValue for Count {
    fn preserved_value(self) -> PreservedNative {
        PreservedNative::Text(format!("count: {}", self.0))
    }
}

#[command]
fn unit_cmd() {}

#[command]
fn text_cmd() -> String {
    "hello".to_string()
}

#[command]
fn code_cmd() -> ExitCode {
    ExitCode::from(3)
}

#[command]
fn fallible_text() -> Result<String, CommandError> {
    Ok("ok".to_string())
}

#[command]
fn custom_cmd() -> Count {
    Count(3)
}

#[command]
async fn async_text() -> String {
    "async".to_string()
}

fn main() {
    assert_eq!(text_cmd(), "hello");
    assert_eq!(custom_cmd().0, 3);
}
