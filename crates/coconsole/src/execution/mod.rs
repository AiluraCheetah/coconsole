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
pub use abi::{
    AsyncAdapter, SyncAdapter, SyncOutcome, generated_invocation_context, missing_service_registry,
    resolve_service_error, validate_sync_handler,
};
pub(crate) use fold::ExecOutcome;
#[cfg(feature = "tokio")]
pub(crate) use fold::unwrap_invoke;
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
use root::block_on_tokio;
#[cfg(feature = "tokio")]
pub use root::execute_root_tokio;
pub use root::{execute_root, execute_root_async};

#[cfg(test)]
mod tests;
