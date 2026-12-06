// Reject unsafe handlers at their original declaration, not inside the generated adapter.
#[coco_alias::poc_command]
pub unsafe fn unsafe_handler(value: u8) -> u8 { // primary
    value
}
