// The generated companion cannot overwrite an existing module of the same name.
pub mod duplicate {}

#[coco_alias::poc_command] // primary
pub fn duplicate(value: u8) -> u8 {
    value
}
