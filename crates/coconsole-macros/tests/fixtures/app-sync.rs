#[renamed_facade::services]
mod svc {
    use renamed_facade::service;

    #[service]
    pub fn config() -> String {
        "ready".to_string()
    }
}

#[renamed_facade::commands]
mod cmds {
    use renamed_facade::command;

    #[command]
    pub fn greet() -> String {
        "hi".to_string()
    }
}

#[renamed_facade::hooks]
mod hks {
    use renamed_facade::{CommandError, before};

    #[before]
    pub fn guard() -> Result<(), CommandError> {
        Ok(())
    }
}

renamed_facade::app! {
    name: "tool",
    services: [crate::svc],
    commands: [crate::cmds],
    hooks: [crate::hks]
}

fn main() {
    // Without `flavor:`, no Tokio entrypoint is emitted, so this
    // builds with no facade features at all.
    let built = app::build();
    assert!(built.is_ok());
}
