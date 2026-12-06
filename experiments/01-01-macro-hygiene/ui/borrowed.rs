#[coco_alias::poc_command]
pub fn borrowed(value: &str) -> usize { // primary
    value.len()
}
