//! Compile-pass and runtime fixtures for the isolated macro experiment.

use ::coco_alias::poc_command;

pub mod api {
    // Re-export the attribute through a different path, rather than using the macro crate.
    pub use ::coco_alias::poc_command as command;
}

// These names would be captured by an unqualified runtime/type lookup.
pub mod coco_alias {
    pub struct Descriptor;
}
pub struct Descriptor;

#[poc_command]
pub fn increment(value: u8) -> u8 {
    value + 1
}

#[poc_command]
#[cfg(feature = "extras")]
pub fn gated(value: u8) -> u8 {
    value * 2
}

#[poc_command]
#[cfg_attr(not(feature = "extras"), cfg(any()))]
pub fn gated_attribute(value: u8) -> u8 {
    value * 3
}

#[cfg(feature = "extras")]
#[poc_command]
pub fn gated_first(value: u8) -> u8 {
    value * 4
}

pub mod nested {
    pub struct Amount(pub u8);

    #[crate::api::command]
    pub fn amount(value: Amount) -> Amount {
        Amount(value.0 + 2)
    }

    #[crate::api::command]
    pub(crate) fn crate_visible(value: u8) -> u8 {
        value + 3
    }

    #[crate::api::command]
    pub(super) async fn async_visible(value: u8) -> u8 {
        value + 4
    }

    #[crate::api::command]
    fn private(value: u8) -> u8 {
        value + 5
    }

    pub fn call_private(value: u8) -> (u8, u8) {
        (private(value), private::invoke(value))
    }
}

pub use nested::amount as reexported_amount;

pub fn call_scoped(value: u8) -> u8 {
    nested::crate_visible(value) + nested::crate_visible::invoke(value)
}

pub async fn call_async_scoped(value: u8) -> (u8, u8) {
    (
        nested::async_visible(value).await,
        nested::async_visible::invoke(value).await,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    #[test]
    fn original_adapter_and_descriptor_agree() {
        assert_eq!(increment(2), increment::invoke(2));
        let descriptor: ::coco_alias::Descriptor = increment::DESCRIPTOR;
        assert_eq!(descriptor.name, "increment");
        assert!(!descriptor.asynchronous);
    }

    #[test]
    fn reexports_and_visibility_preserve_calls() {
        assert_eq!(reexported_amount(nested::Amount(3)).0, 5);
        assert_eq!(reexported_amount::invoke(nested::Amount(3)).0, 5);
        let descriptor = reexported_amount::DESCRIPTOR;
        assert_eq!(descriptor.name, "amount");
        assert_eq!(call_scoped(2), 10);
        assert_eq!(nested::call_private(2), (7, 7));
    }

    #[test]
    fn async_adapter_can_run_without_a_runtime_in_this_fixture() {
        let mut context = Context::from_waker(Waker::noop());
        let mut original_and_adapter = pin!(call_async_scoped(2));
        assert_eq!(
            original_and_adapter.as_mut().poll(&mut context),
            Poll::Ready((6, 6))
        );
    }

    #[cfg(feature = "extras")]
    #[test]
    fn enabled_cfg_preserves_all_adapters() {
        assert_eq!(gated(2), gated::invoke(2));
        assert_eq!(gated_attribute(2), gated_attribute::invoke(2));
        assert_eq!(gated_first(2), gated_first::invoke(2));
    }
}
