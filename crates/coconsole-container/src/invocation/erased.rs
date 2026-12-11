//! Erased invocation contracts: boxed results and dependency-failure
//! payloads crossing the typed/erased boundary.

use std::any::Any;
use std::future::Future;
use std::pin::Pin;

use crate::FrozenServices;

/// Erased synchronous invocation emitted by a service declaration.
///
/// The generated invoker boxes the constructed value on success. On failure
/// it reports [`ErasedInvokeError::Constructor`] for the constructor's own
/// error or [`ErasedInvokeError::Dependency`] for a failed dependency
/// resolution. The payload keeps the failure's source where its type
/// supports it (see [`ErasedConstructorError`]) and its `Display` message
/// otherwise, so erased consumers keep both without naming the concrete
/// error type in the resolution signature. It lets consumers resolve a
/// service without naming the descriptor's invocation shape, which encodes
/// whether the constructor declares dependencies or tolerates fallibility.
#[doc(hidden)]
pub type ErasedServiceInvoker = fn(&FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError>;

/// Erased asynchronous invocation emitted by an async service declaration.
///
/// The generated invoker returns a future that resolves the declared
/// dependencies through the frozen registry and then runs the async
/// constructor, boxing its value. Polling that future is the executor's job;
/// resolution adds no blocking wait for async singleton coordination and
/// drives no hidden runtime; synchronous constructors still run inline on
/// the polling thread and may block it. Failure modes mirror
/// [`ErasedServiceInvoker`].
/// Boxed future returned by an erased asynchronous invoker.
#[doc(hidden)]
pub type ErasedAsyncFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Box<dyn Any>, ErasedInvokeError>> + Send + 'a>>;

/// Function pointer erasing an asynchronous constructor invocation.
#[doc(hidden)]
pub type ErasedAsyncServiceInvoker = for<'a> fn(&'a FrozenServices) -> ErasedAsyncFuture<'a>;

/// Failure mode of an erased invocation.
#[doc(hidden)]
pub enum ErasedInvokeError {
    /// The descriptor carries no erased invoker for the requested mode (for
    /// example a manual descriptor).
    Unsupported,
    /// A dependency of the requested service failed to resolve. The payload
    /// carries that resolution failure (with the failing dependency key),
    /// kept distinct from the requested constructor's own error.
    Dependency(Box<dyn Any>),
    /// The constructor ran and returned its error. The payload preserves
    /// the error as its source where the error type supports it, and its
    /// message otherwise.
    Constructor(Box<dyn Any>),
}

impl core::fmt::Debug for ErasedInvokeError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Unsupported => write!(formatter, "Unsupported"),
            Self::Dependency(_) => write!(formatter, "Dependency(..)"),
            Self::Constructor(_) => write!(formatter, "Constructor(..)"),
        }
    }
}
