// A direct false cfg must erase the descriptor and avoid resolving the disabled handler's types.
#[coco_alias::poc_command]
#[cfg(any())]
pub fn erased(value: MissingType) -> MissingType {
    value
}

pub const MISSING: coco_alias::Descriptor = erased::DESCRIPTOR; // primary
