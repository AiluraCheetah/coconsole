//! Test-only descriptor surface. Not a Coconsole API.

pub use coconsole_poc_macros::{fixed_path, poc_command};

#[doc(hidden)]
#[derive(Debug, PartialEq, Eq)]
pub struct Descriptor {
    pub name: &'static str,
    pub asynchronous: bool,
}

#[cfg(test)]
mod tests {
    #[super::poc_command]
    fn in_runtime(value: u8) -> u8 {
        value + 1
    }

    #[test]
    fn runtime_package_resolves_itself() {
        let descriptor: crate::Descriptor = in_runtime::DESCRIPTOR;
        assert_eq!(descriptor.name, "in_runtime");
        assert_eq!(in_runtime(2), in_runtime::invoke(2));
    }
}
