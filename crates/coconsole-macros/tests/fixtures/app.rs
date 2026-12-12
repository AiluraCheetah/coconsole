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
    hooks: [crate::hks],
    sync_hooks: derived,
    flavor: multi_thread
}

fn main() {
    // `app!` generates build/run entry points; both flavors compile.
    let built = app::build();
    let _ = &built;
    let built_sync = app::build_sync();
    let _ = &built_sync;
}
