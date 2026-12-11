//! Erased invocation contracts: boxed results and dependency-failure
//! payloads crossing the typed/erased boundary.

use std::any::Any;
use std::future::Future;
use std::pin::Pin;

use crate::FrozenServices;

/// Erased synchronous invocation emitted by a service declaration.
///
/// Boxes the constructed value; failures carry the source where the error
/// type supports it (see [`ErasedConstructorError`]).
#[doc(hidden)]
pub type ErasedServiceInvoker = fn(&FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError>;

/// Boxed future returned by an erased asynchronous invoker. Polling it is
/// the executor's job; sync constructors inside may block the polling thread.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erased_invoke_error_debug_names_every_variant() {
        assert_eq!(
            format!("{:?}", ErasedInvokeError::Unsupported),
            "Unsupported"
        );
        assert_eq!(
            format!("{:?}", ErasedInvokeError::Dependency(Box::new(1u32))),
            "Dependency(..)"
        );
        assert_eq!(
            format!("{:?}", ErasedInvokeError::Constructor(Box::new(1u32))),
            "Constructor(..)"
        );
    }
}
