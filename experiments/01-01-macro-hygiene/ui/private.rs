mod handlers {
    #[coco_alias::poc_command]
    fn hidden(value: u8) -> u8 {
        value
    }
}

pub const MISSING: coco_alias::Descriptor = handlers::hidden::DESCRIPTOR; // primary
