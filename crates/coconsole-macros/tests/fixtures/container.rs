use renamed_facade::{Commands, Services, compose_hooks, compose_services};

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

fn main() {
    // Each container attribute generates `register_all` for its items.
    svc::register_all(&mut Services::new()).unwrap();
    let frozen = compose_services!(svc).unwrap();
    let _ = &frozen;
    let commands = Commands::compose(|commands| cmds::register_all(commands)).unwrap();
    let _ = &commands;
    let hooks = compose_hooks!(hks).unwrap();
    let _ = &hooks;
}
