use ::renamed_facade::__internal::{NativeReturn, PreservedNative};

impl NativeReturn for String {
    fn preserved(self) -> PreservedNative {
        PreservedNative::Text(self)
    }
}

fn main() {}
