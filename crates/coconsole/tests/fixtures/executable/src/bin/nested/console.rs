//! Ordinary explicit registration functions; nothing is discovered at runtime.

use coconsole::Commands;

pub fn register(commands: &mut Commands) {
    commands.group("project", project);
}

fn project(commands: &mut Commands) {
    commands.group("ci", |commands| {
        commands.register(super::build::COMMAND);
        commands.register(super::status::COMMAND);
        commands.register(super::unsupported::COMMAND);
    });
}
