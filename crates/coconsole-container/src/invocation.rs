//! Typed invocation contract for generated dependent service constructors.

use std::{any::Any, future::Future, pin::Pin};

use crate::{
    AsyncTransientConstructor, ErasedConstructorError, FrozenServices, ResolveError,
    SyncTransientConstructor,
};

/// Failure of a generated typed service invocation.
///
/// A generated dependent constructor resolves its declared dependencies
/// before the constructor runs. A failed resolution is
/// [`Dependency`](Self::Dependency), kept distinct from the constructor's
/// own [`Constructor`](Self::Constructor) error so typed resolution mirrors
/// the erased path's failure semantics instead of panicking.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TypedInvokeError<E> {
    /// A declared dependency failed to resolve. The key names the failing
    /// dependency as declared by the constructor parameter; the carried
    /// error is that resolution failure with its constructor errors erased
    /// (preserving their sources where the error type supports it),
    /// matching what erased resolution reports for the same failure.
    Dependency(&'static str, ResolveError<ErasedConstructorError>),
    /// The constructor ran and returned its own error.
    Constructor(E),
}

impl<E: core::fmt::Display> core::fmt::Display for TypedInvokeError<E> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Dependency(name, error) => write!(formatter, "dependency '{name}': {error}"),
            Self::Constructor(error) => write!(formatter, "{error}"),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for TypedInvokeError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Dependency(_, error) => Some(error),
            Self::Constructor(error) => Some(error),
        }
    }
}

/// Erases a trait dependency resolution failure's constructor errors.
///
/// Generated typed invokers route trait-binding dependency failures through
/// here so the carried [`TypedInvokeError::Dependency`] failure matches the
/// resolution failure erased invocation reports, while the requested
/// service's own constructor error keeps its concrete type. Where the
/// retained [`ConstructorFailure`](crate::ConstructorFailure) error was
/// captured in `Send + Sync` form it becomes the erased error's source,
/// so its chain survives alongside the message; otherwise only the
/// message survives (see [`ErasedConstructorError`](crate::ErasedConstructorError)).
/// Erased dependency failures already carry [`ErasedConstructorError`] and
/// pass through unchanged, so no generic `Display` bound is imposed on any
/// dependency's constructor error type: a dependency whose error has no
/// `Display` implementation arrives here already erased to the generic
/// message by its own erased invoker.
#[doc(hidden)]
pub fn erase_trait_resolution_error(
    error: ResolveError<crate::ConstructorFailure>,
) -> ResolveError<ErasedConstructorError> {
    error.map_constructor(ErasedConstructorError::from_constructor_failure)
}

/// Typed invocation contract emitted for a dependent synchronous constructor.
///
/// The wrapped function resolves the declared dependencies through the
/// frozen registry and returns the constructor's output or a
/// [`TypedInvokeError`]; resolution failures never panic. This is the typed
/// counterpart of [`crate::ErasedServiceInvoker`]: it lets consumers resolve a
/// dependent service while keeping the constructor's concrete error type.
#[doc(hidden)]
pub struct TypedServiceInvoker<T, E>(pub fn(&FrozenServices) -> Result<T, TypedInvokeError<E>>);

// Manual `Clone`/`Copy`/`PartialEq`/`Eq`: the wrapped function pointer has
// these traits without bounds on `T` or `E`, and descriptors inherit the
// conditional implementations from the invocation type. Deriving would
// impose `T`/`E` bounds the fn-pointer contract never had.
#[allow(clippy::non_canonical_clone_impl)]
impl<T, E> Clone for TypedServiceInvoker<T, E> {
    fn clone(&self) -> Self {
        Self(self.0)
    }
}

impl<T, E> Copy for TypedServiceInvoker<T, E> {}

impl<T, E> PartialEq for TypedServiceInvoker<T, E> {
    fn eq(&self, other: &Self) -> bool {
        ::std::ptr::fn_addr_eq(self.0, other.0)
    }
}

impl<T, E> Eq for TypedServiceInvoker<T, E> {}

impl<T, E> core::fmt::Debug for TypedServiceInvoker<T, E> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_tuple("TypedServiceInvoker")
            .field(&self.0)
            .finish()
    }
}

/// Typed invocation contract emitted for an asynchronous service constructor.
///
/// The wrapped function resolves the declared dependencies through the
/// frozen registry when polled and returns the constructor's output or a
/// [`TypedInvokeError`]; polling it adds no blocking wait for async
/// singleton coordination. This is the asynchronous
/// counterpart of [`TypedServiceInvoker`]: it lets consumers resolve an
/// async service while keeping the constructor's concrete error type.
type TypedAsyncFuture<'a, T, E> =
    Pin<Box<dyn Future<Output = Result<T, TypedInvokeError<E>>> + Send + 'a>>;

#[doc(hidden)]
pub struct TypedAsyncServiceInvoker<T, E>(
    pub for<'a> fn(&'a FrozenServices) -> TypedAsyncFuture<'a, T, E>,
);

// Manual `Clone`/`Copy`/`PartialEq`/`Eq`: the wrapped function pointer has
// these traits without bounds on `T` or `E`, and descriptors inherit the
// conditional implementations from the invocation type. Deriving would
// impose `T`/`E` bounds the fn-pointer contract never had.
#[allow(clippy::non_canonical_clone_impl)]
impl<T, E> Clone for TypedAsyncServiceInvoker<T, E> {
    fn clone(&self) -> Self {
        Self(self.0)
    }
}

impl<T, E> Copy for TypedAsyncServiceInvoker<T, E> {}

impl<T, E> PartialEq for TypedAsyncServiceInvoker<T, E> {
    fn eq(&self, other: &Self) -> bool {
        ::std::ptr::fn_addr_eq(self.0, other.0)
    }
}

impl<T, E> Eq for TypedAsyncServiceInvoker<T, E> {}

impl<T, E> core::fmt::Debug for TypedAsyncServiceInvoker<T, E> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.debug_tuple("TypedAsyncServiceInvoker").finish()
    }
}

impl<T, E> AsyncTransientConstructor<T> for TypedAsyncServiceInvoker<T, E> {
    type Error = TypedInvokeError<E>;

    fn call<'a>(&'a self, services: &'a FrozenServices) -> TypedAsyncFuture<'a, T, E> {
        (self.0)(services)
    }

    fn into_resolve_error(error: Self::Error) -> ResolveError<Self::Error> {
        match error {
            TypedInvokeError::Dependency(name, error) => {
                ResolveError::Dependency(TypedInvokeError::Dependency(name, error))
            }
            TypedInvokeError::Constructor(error) => {
                ResolveError::Constructor(TypedInvokeError::Constructor(error))
            }
        }
    }
}

impl<T, E> SyncTransientConstructor<T> for TypedServiceInvoker<T, E> {
    type Error = TypedInvokeError<E>;

    fn call(&self, services: &FrozenServices) -> Result<T, Self::Error> {
        (self.0)(services)
    }

    fn into_resolve_error(error: Self::Error) -> ResolveError<Self::Error> {
        match error {
            TypedInvokeError::Dependency(name, error) => {
                ResolveError::Dependency(TypedInvokeError::Dependency(name, error))
            }
            TypedInvokeError::Constructor(error) => {
                ResolveError::Constructor(TypedInvokeError::Constructor(error))
            }
        }
    }
}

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

/// Opaque invocation contract carried by a service descriptor.
///
/// Generated code constructs this value; consumers inspect the descriptor
/// without calling it. The wrapped value is intentionally not executable
/// through this contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Invocation<I> {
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
