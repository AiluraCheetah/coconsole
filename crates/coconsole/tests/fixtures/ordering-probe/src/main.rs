//! Ordering probe fixture for commit-order evidence (#29 / POC-04).
//!
//! Each mode is one trace case driven through the real process entry
//! point (`run`). Handler and hook markers are consumer writes to
//! stdout (flushed), so against the framework's own render -- made
//! visible by the parent test redirecting stdout and stderr to one
//! file -- the merged trace shows when the primary outcome commits
//! relative to after/finally execution.
//!
//! Mode comes from `COCONSOLE_ORDERING_PROBE`.

use std::io::Write;

use coconsole::{Application, CommandError, Hooks, after, command, finally};

fn trace(line: &str) {
    println!("{line}");
    let _ = std::io::stdout().flush();
}

#[command]
fn ok_handler() -> String {
    trace("TRACE handler");
    "primary-out".to_string()
}

#[command]
fn failing_handler() -> Result<String, CommandError> {
    trace("TRACE handler");
    Err(CommandError::general("handler failed"))
}

#[command]
fn unit_handler() {
    trace("TRACE handler");
}

#[command]
fn explicit_handler() -> String {
    // Consumer-owned output: written during the handler, before any
    // framework render decision can apply.
    trace("TRACE explicit");
    "primary-out".to_string()
}

#[after]
fn after_fail() -> Result<(), CommandError> {
    trace("TRACE after");
    Err(CommandError::invalid_usage("after failed"))
}

#[finally]
fn finally_fail() -> Result<(), CommandError> {
    trace("TRACE finally");
    Err(CommandError::custom(7, "finally failed")
        .expect("7 is a valid custom code on every platform"))
}

fn main() -> std::process::ExitCode {
    match std::env::var("COCONSOLE_ORDERING_PROBE").as_deref() {
        Ok("handler-ok-finally-fails") => {
            let hooks = Hooks::compose(|hooks| {
                hooks.register(finally_fail::HOOK);
            })
            .unwrap();
            Application::new("ordering-probe")
                .hooks(hooks)
                .root(ok_handler::COMMAND)
                .unwrap()
                .run()
        }
        Ok("handler-fails-finally-fails") => {
            let hooks = Hooks::compose(|hooks| {
                hooks.register(finally_fail::HOOK);
            })
            .unwrap();
            Application::new("ordering-probe")
                .hooks(hooks)
                .root(failing_handler::COMMAND)
                .unwrap()
                .run()
        }
        Ok("finally-fails-no-primary") => {
            let hooks = Hooks::compose(|hooks| {
                hooks.register(finally_fail::HOOK);
            })
            .unwrap();
            Application::new("ordering-probe")
                .hooks(hooks)
                .root(unit_handler::COMMAND)
                .unwrap()
                .run()
        }
        Ok("after-interplay") => {
            let hooks = Hooks::compose(|hooks| {
                hooks.register(after_fail::HOOK);
                hooks.register(finally_fail::HOOK);
            })
            .unwrap();
            Application::new("ordering-probe")
                .hooks(hooks)
                .root(ok_handler::COMMAND)
                .unwrap()
                .run()
        }
        Ok("explicit-output") => {
            let hooks = Hooks::compose(|hooks| {
                hooks.register(finally_fail::HOOK);
            })
            .unwrap();
            Application::new("ordering-probe")
                .hooks(hooks)
                .root(explicit_handler::COMMAND)
                .unwrap()
                .run()
        }
        Ok("machine-handler-ok-finally-fails") => {
            let hooks = Hooks::compose(|hooks| {
                hooks.register(finally_fail::HOOK);
            })
            .unwrap();
            Application::new("ordering-probe")
                .hooks(hooks)
                .root(ok_handler::COMMAND)
                .unwrap()
                .run()
        }
        Ok("machine-handler-fails-finally-fails") => {
            let hooks = Hooks::compose(|hooks| {
                hooks.register(finally_fail::HOOK);
            })
            .unwrap();
            Application::new("ordering-probe")
                .hooks(hooks)
                .root(failing_handler::COMMAND)
                .unwrap()
                .run()
        }
        _ => {
            eprintln!("unknown COCONSOLE_ORDERING_PROBE mode");
            std::process::ExitCode::from(2)
        }
    }
}
