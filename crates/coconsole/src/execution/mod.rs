//! Execution through generated command descriptors: the synchronous path,
//! the caller-polled asynchronous path, and — behind the `tokio` feature —
//! the framework-owned runtime entry (`current_thread` by default,
//! `multi_thread` only through the declarative opt-in before running).

mod abi;
mod fold;
mod nested;
mod tree;

#[cfg(feature = "tokio")]
pub use abi::TokioFlavor;
pub(crate) use abi::resolve_output_mode;
pub use abi::{
    AsyncAdapter, SyncAdapter, SyncOutcome, generated_invocation_context, missing_service_registry,
    resolve_service_error, validate_sync_handler,
};
pub(crate) use fold::{ExecOutcome, execute_full, execute_full_async, parse, plain_result};
#[cfg(feature = "tokio")]
pub use nested::execute_nested_tokio;
pub use nested::{execute_nested, execute_nested_async};
pub(crate) use tree::TreeExec;

mod globals;
mod planned;

pub use globals::{GlobalFlags, generated_globals, take_globals};
pub use planned::{Confirmer, run_planned};

mod root;

#[cfg(feature = "tokio")]
pub use crate::application::execute_root_tokio;
pub use crate::application::{execute_root, execute_root_async};
#[cfg(feature = "tokio")]
pub(crate) use root::execute_tokio_full_with;

#[cfg(test)]
mod tests;
