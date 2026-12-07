pub use coco_base::commands;
pub use coco_base::commands::status;
use coconsole::Commands;

#[coconsole::command]
pub fn own_a() -> String {
    "a own".to_string()
}

pub fn register(commands: &mut Commands) {
    commands.register(coco_base::commands::status::COMMAND);
    commands.register(own_a::COMMAND);
}

pub fn register_group(commands: &mut Commands) {
    coco_base::register_group(commands);
    commands.register(own_a::COMMAND);
}
