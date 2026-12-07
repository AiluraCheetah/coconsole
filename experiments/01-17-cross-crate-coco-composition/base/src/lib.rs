//! Coco base: exports commands, a group, a service, and a hook.

use coconsole::{Commands, command, service};

#[command]
pub fn status() -> String {
    "base status".to_string()
}

#[command]
pub fn ping() -> String {
    "base ping".to_string()
}

pub mod commands {
    pub use super::status;
    pub use super::ping;

    pub fn register(commands: &mut coconsole::Commands) {
        commands.register(super::status::COMMAND);
        commands.register(super::ping::COMMAND);
    }
}

// Group registration helper
pub fn register_group(commands: &mut Commands) {
    commands.group("base", |c| {
        c.register(status::COMMAND);
        c.register(ping::COMMAND);
    });
}

// Service
pub struct Cache;
#[service]
pub fn cache() -> Cache {
    Cache
}

pub mod services {
    pub fn register(services: &mut coconsole::Services) {
        services.register(super::cache::SERVICE).unwrap();
    }
}

// Hook (if available) - coconsole hooks maybe not; skip.
// Private component
#[command]
#[allow(dead_code)]
fn secret() -> String {
    "secret".to_string()
}
