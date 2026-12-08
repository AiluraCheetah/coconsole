//! Global flags belong to the root registration, not to individual commands.

use coconsole::{Commands, console};

#[console(globals = super::GlobalFlags)]
pub fn register(commands: &mut Commands) {
    commands.register(super::show::COMMAND);
    commands.register(super::boom::COMMAND);
    commands.register(super::plain::COMMAND);
}
