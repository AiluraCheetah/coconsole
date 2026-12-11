//! Typed native returns preserved to the output layer.
//!
//! This module is the single output pipeline's normalization stage for
//! handler returns. A typed value is preserved by Rust type identity,
//! never stringified, and custom [`CommandOutput`] values normalize
//! through [`normalize_command_output`] at this same stage. The items
//! are re-exported through `text_output` so the doc-hidden
//! `__internal` generated-code paths are unchanged.

mod invoke;
mod preserved;
mod traits;

pub use invoke::{
    invoke_native, invoke_native_async, invoke_native_async_erased, invoke_native_async_with_mode,
    invoke_native_erased, invoke_native_with_mode, normalize_native_return,
    preserve_erased_native_return,
};
pub(crate) use preserved::binary_exit_code;
pub use preserved::{
    PreservedNative, normalize_command_output, normalize_command_output_preserved,
};
pub use traits::{MachineCapable, NativeReturn, NativeValue};
