pub struct Amount;

mod handlers {
    #[coco_alias::poc_command]
    pub fn convert(value: super::Amount) -> super::Amount { // primary
        value
    }
}
