use ::renamed_facade::{before, command, service};

pub struct Database;

mod commands {
    use ::renamed_facade::command;

    // A direct false cfg removes both the original function and its companion.
    #[command]
    #[cfg(any())]
    pub fn disabled() {}

    // Nested cfg_attr must gate the companion just like a direct cfg.
    #[command]
    #[cfg_attr(all(), cfg_attr(all(), cfg(any())))]
    pub fn disabled_nested() {}

    pub mod private_scope {
        // This private handler's companion must not become public.
        #[::renamed_facade::command]
        fn private() {}
    }
}

mod hooks {
    use renamed_facade::before;

    // A false cfg removes the hook function and its companion.
    #[before]
    #[cfg(any())]
    pub fn disabled() -> Result<(), renamed_facade::CommandError> {
        Ok(())
    }

    // Nested cfg_attr gates the companion too.
    #[before]
    #[cfg_attr(all(), cfg_attr(all(), cfg(any())))]
    pub fn disabled_nested() -> Result<(), renamed_facade::CommandError> {
        Ok(())
    }

    pub mod private_scope {
        use renamed_facade::before;

        // The companion inherits the hook function's private visibility.
        #[before]
        fn private() -> Result<(), renamed_facade::CommandError> {
            Ok(())
        }
    }
}

mod services {
    use ::renamed_facade::service;

    // A direct false cfg removes both the original constructor and its companion.
    #[service]
    #[cfg(any())]
    pub fn disabled() -> super::Database {
        super::Database
    }

    // Nested cfg_attr must gate the companion just like a direct cfg.
    #[service]
    #[cfg_attr(all(), cfg_attr(all(), cfg(any())))]
    pub fn disabled_nested() -> super::Database {
        super::Database
    }
}

fn main() {
    // The declarations and descriptors are checked separately so leaked
    // companions cannot pass; outside callers cannot reach private ones.
    commands::disabled();
    let _ = commands::disabled::COMMAND;
    commands::disabled_nested();
    let _ = commands::disabled_nested::COMMAND;
    let _ = commands::private_scope::private::COMMAND;
    hooks::disabled();
    let _ = hooks::disabled::HOOK;
    hooks::disabled_nested();
    let _ = hooks::disabled_nested::HOOK;
    let _ = hooks::private_scope::private::HOOK;
    services::disabled();
    let _ = services::disabled::SERVICE;
    services::disabled_nested();
    let _ = services::disabled_nested::SERVICE;
}
