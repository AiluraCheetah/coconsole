// A destructured parameter is not a plain binding for an invocation adapter.
#[coco_alias::poc_command]
pub fn pair((left, right): (u8, u8)) -> u8 { // primary
    left + right
}
