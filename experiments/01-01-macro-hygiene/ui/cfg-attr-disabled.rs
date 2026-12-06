// A false cfg nested in cfg_attr must erase both the handler and its descriptor.
#[coco_alias::poc_command]
#[cfg_attr(all(), cfg(any()))]
pub fn erased(value: MissingType) -> MissingType {
    value
}

pub const MISSING: coco_alias::Descriptor = erased::DESCRIPTOR; // primary
