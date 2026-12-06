// Reject a generic handler at its declaration until generic adapters are supported.
#[coco_alias::poc_command]
pub fn generic<T>(value: T) -> T { // primary
    value
}
