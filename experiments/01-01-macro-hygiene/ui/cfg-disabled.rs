#[coco_alias::poc_command]
#[cfg(any())]
pub fn erased(value: MissingType) -> MissingType {
    value
}

pub const MISSING: coco_alias::Descriptor = erased::DESCRIPTOR; // primary
