//! Global flags belong to the root registration, not to individual commands.

use coconsole::{Commands, console};

#[console(globals = super::GlobalFlags)]
pub fn register(commands: &mut Commands) {
    commands.group("project", |commands| {
        commands.register(super::inspect::COMMAND);
        commands.register(super::plain::COMMAND);
        commands.register(super::mismatch::COMMAND);
    });
}
