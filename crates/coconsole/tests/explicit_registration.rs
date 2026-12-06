//! Reproduce with `cargo test -p coconsole --test explicit_registration --locked`.

use coconsole::{Commands, RegistrationError, command};

#[path = "fixtures/registration/console.rs"]
mod console;

#[command]
fn initialize() {
    panic!("registration must not invoke the synchronous handler");
}

#[command]
async fn build_project() {
    panic!("registration must not poll the asynchronous handler");
}

#[command]
fn hidden_preview() {}

#[test]
fn only_explicit_console_entries_are_visible() {
    let _: fn() = hidden_preview;
    let commands = Commands::compose(console::register).unwrap();
    // Declaration order is preserved, and an unregistered attribute is not discovery.
    assert_eq!(
        commands.names().collect::<Vec<_>>(),
        ["initialize", "build-project"]
    );
    assert_eq!(commands.resolve("build-project"), Some("build-project"));
    assert_eq!(commands.resolve("hidden-preview"), None);
}

#[test]
fn a_duplicate_never_publishes_a_partial_command_set() {
    let error = Commands::compose(|commands| {
        console::register(commands);
        // Both prior entries were valid, but the duplicate invalidates the whole set.
        commands.register(build_project::COMMAND);
    })
    .unwrap_err();
    assert_eq!(
        error,
        RegistrationError::DuplicateSpelling {
            spelling: "build-project",
            first: "build_project",
            second: "build_project",
        }
    );
    assert!(error.to_string().contains("build-project"));
}
