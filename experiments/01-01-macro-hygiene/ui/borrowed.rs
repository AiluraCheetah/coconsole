// Reject a directly borrowed parameter at its type rather than emitting an invalid invoker.
#[coco_alias::poc_command]
pub fn borrowed(value: &str) -> usize { // primary
    value.len()
}
