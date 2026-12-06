//! This is the consumer's explicit composition file.

use coconsole::Commands;

pub fn register(commands: &mut Commands) {
    commands.register(super::initialize::COMMAND);
    commands.register(super::build_project::COMMAND);
}
