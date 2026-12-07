use coconsole::Commands;

#[coconsole::command]
pub fn own_b() -> String {
    "b own".to_string()
}

pub fn register(commands: &mut Commands) {
    coco_base::register_group(commands);
    commands.register(own_b::COMMAND);
}
