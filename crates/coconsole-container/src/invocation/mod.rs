//! Typed invocation contract for generated dependent service constructors.

mod erased;
mod typed;

pub use erased::{
    ErasedAsyncFuture, ErasedAsyncServiceInvoker, ErasedInvokeError, ErasedServiceInvoker,
};
pub use typed::{
    TypedAsyncServiceInvoker, TypedInvokeError, TypedServiceInvoker, erase_trait_resolution_error,
};

/// Opaque invocation contract carried by a service descriptor.
///
/// Generated code constructs this value; consumers inspect the descriptor
/// without calling it. The wrapped value is intentionally not executable
/// through this contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Invocation<I> {
    /// The opaque generated invocation value.
    inner: I,
}

impl<I> Invocation<I> {
    /// Wraps a generated invocation contract.
    pub const fn new(inner: I) -> Self {
        Self { inner }
    }

    /// Borrows the opaque invocation contract.
    pub const fn as_inner(&self) -> &I {
        &self.inner
    }
}
