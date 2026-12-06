//! Application fixture: each ordinary registration function owns one scope.

use coconsole::Commands;

pub fn register(commands: &mut Commands) {
    commands.register(super::build::COMMAND);
    commands.group("project", project);
}

fn project(commands: &mut Commands) {
    commands.register(super::build::COMMAND);
    commands.register(super::deploy::COMMAND);
    commands.group("ci", ci);
}

fn ci(commands: &mut Commands) {
    commands.register(super::build::COMMAND);
}
