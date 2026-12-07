//! Ordinary explicit registration functions; nothing is discovered at runtime.

use coconsole::{Commands, command};

#[command(reuse = super::status, name = "status")]
struct StatusRegistration;

pub fn register(commands: &mut Commands) {
    commands.group("project", project);
}

fn project(commands: &mut Commands) {
    commands.group("ci", |commands| {
        commands.register(super::build::COMMAND);
        commands.register(StatusRegistration::COMMAND);
        commands.register(super::unsupported::COMMAND);
    });
}
