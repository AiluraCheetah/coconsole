// The manifest-aware adapter must compile when Cargo renames the facade dependency.
use coco_alias::poc_command;

#[poc_command]
pub fn identity(value: u8) -> u8 {
    value
}

pub fn compare(value: u8) -> (u8, u8) {
    (identity(value), identity::invoke(value))
}
