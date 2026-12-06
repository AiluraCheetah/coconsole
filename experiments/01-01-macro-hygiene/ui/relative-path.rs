// Negative control: a nested adapter misresolves super-relative signature types.
pub struct Amount;

mod handlers {
    #[coco_alias::poc_command]
    pub fn convert(value: super::Amount) -> super::Amount { // primary
        value
    }
}
