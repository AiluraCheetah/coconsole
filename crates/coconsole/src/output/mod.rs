//! Native text outcomes and the portable process exit boundary.
//!
//! Every framework text write runs through the single output pipeline in
//! this module: normalization of the dispatch result, then
//! rendering and stream write with secondary-failure reporting, then the
//! process status those stages decide. There is no second rendering
//! path: the process entry point and the in-process captured entry
//! point share every stage and differ only in sink binding and in how a
//! write failure at the boundary surfaces.
//!
//! Typed native values reach the normalization stage preserved
//! as a [`PreservedNative`]: a non-`String` success such as
//! an `ExitCode` arrives as a status, never stringified. The
//! doc-hidden `__internal` `NativeValue`/`NativeReturn` seam is the
//! compile-time bound generated adapters check against; it is not the
//! public `CommandOutput` trait, whose values normalize through
//! [`normalize_command_output`] at this same stage. The typed-secret
//! redaction boundary sits at the same normalization
//! stage, before any stream write: a [`Secret`](crate::Secret) reaching
//! this stage fails the invocation instead of rendering.

pub use native_return::{
    MachineCapable, NativeReturn, NativeValue, PreservedNative, invoke_native, invoke_native_async,
    invoke_native_async_erased, invoke_native_async_with_mode, invoke_native_erased,
    invoke_native_with_mode, normalize_command_output, normalize_command_output_preserved,
    normalize_native_return, preserve_erased_native_return,
};

mod message;
mod mode;
pub(crate) mod native_return;
mod normalize;
mod pipeline;
mod render;

pub(crate) use message::{phase_label, write_text_message};
pub use mode::OutputMode;
#[allow(unused_imports)]
pub(crate) use mode::PipelineRendering;
#[allow(unused_imports)]
pub(crate) use pipeline::{
    render_captured_with_rendering, run_text_pipeline_with_rendering,
    write_process_result_full_with_rendering,
};
pub use render::render_text;
#[allow(unused_imports)]
pub(crate) use render::{render_text_with_secondary, render_with_secondary_and_rendering};

#[cfg(test)]
mod tests;
