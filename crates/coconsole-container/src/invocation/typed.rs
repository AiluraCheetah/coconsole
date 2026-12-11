//! Typed constructor invocation contracts and their error channel.

use std::future::Future;
use std::pin::Pin;

use crate::{
    AsyncTransientConstructor, ErasedConstructorError, FrozenServices, ResolveError,
    SyncTransientConstructor,
};

/// Failure of a generated typed service invocation: dependency resolution
/// kept distinct from the constructor's own error, mirroring erased semantics.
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

/// Erases a trait dependency failure's constructor errors, keeping the
/// requested service's own error concrete (see [`ErasedConstructorError`]).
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
/// Maps a typed invocation failure to the resolution error shape both
/// trait implementations report.
fn typed_into_resolve_error<E>(error: TypedInvokeError<E>) -> ResolveError<TypedInvokeError<E>> {
    match error {
        TypedInvokeError::Dependency(name, error) => {
            ResolveError::Dependency(TypedInvokeError::Dependency(name, error))
        }
        TypedInvokeError::Constructor(error) => {
            ResolveError::Constructor(TypedInvokeError::Constructor(error))
        }
    }
}

pub struct TypedServiceInvoker<T, E>(pub fn(&FrozenServices) -> Result<T, TypedInvokeError<E>>);

// Manual `Clone`/`Copy`/`PartialEq`/`Eq`: the wrapped function pointer has
// these traits without bounds on `T` or `E`, and descriptors inherit the
// conditional implementations from the invocation type. Deriving would
// impose `T`/`E` bounds the fn-pointer contract never had.
macro_rules! invoker_fn_traits {
    ($name:ident) => {
        #[allow(clippy::non_canonical_clone_impl)]
        impl<T, E> Clone for $name<T, E> {
            fn clone(&self) -> Self {
                Self(self.0)
            }
        }

        impl<T, E> Copy for $name<T, E> {}

        impl<T, E> PartialEq for $name<T, E> {
            fn eq(&self, other: &Self) -> bool {
                ::std::ptr::fn_addr_eq(self.0, other.0)
            }
        }

        impl<T, E> Eq for $name<T, E> {}
    };
}

invoker_fn_traits!(TypedServiceInvoker);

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

/// Asynchronous counterpart of [`TypedServiceInvoker`].
#[doc(hidden)]
pub struct TypedAsyncServiceInvoker<T, E>(
    pub for<'a> fn(&'a FrozenServices) -> TypedAsyncFuture<'a, T, E>,
);

invoker_fn_traits!(TypedAsyncServiceInvoker);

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
        typed_into_resolve_error(error)
    }
}

impl<T, E> SyncTransientConstructor<T> for TypedServiceInvoker<T, E> {
    type Error = TypedInvokeError<E>;

    fn call(&self, services: &FrozenServices) -> Result<T, Self::Error> {
        (self.0)(services)
    }

    fn into_resolve_error(error: Self::Error) -> ResolveError<Self::Error> {
        typed_into_resolve_error(error)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;
    use std::future::Future;
    use std::pin::Pin;

    use crate::ResolveError;

    use super::*;

    fn invoke_one(_services: &FrozenServices) -> Result<u32, TypedInvokeError<std::io::Error>> {
        Ok(1)
    }

    fn invoke_two(_services: &FrozenServices) -> Result<u32, TypedInvokeError<std::io::Error>> {
        Ok(2)
    }

    #[test]
    fn typed_invoke_error_display_and_source() {
        let constructor = TypedInvokeError::Constructor(std::io::Error::other("boom"));
        assert_eq!(format!("{constructor}"), "boom");
        let source = constructor.source().expect("constructor source");
        assert_eq!(format!("{source}"), "boom");

        let dependency = TypedInvokeError::<std::io::Error>::Dependency(
            "dep",
            ResolveError::Missing { name: "dep" },
        );
        assert!(format!("{dependency}").contains("dep"));
        assert!(dependency.source().is_some());
    }

    #[test]
    fn typed_invokers_compare_by_function_identity_and_debug() {
        let a = TypedServiceInvoker::<u32, std::io::Error>(invoke_one);
        let a2 = TypedServiceInvoker::<u32, std::io::Error>(invoke_one);
        let b = TypedServiceInvoker::<u32, std::io::Error>(invoke_two);
        assert_eq!(a, a2);
        assert_ne!(a, b);
        assert!(format!("{a:?}").contains("TypedServiceInvoker"), "{a:?}");

        fn invoke_async_one<'a>(
            _services: &'a FrozenServices,
        ) -> Pin<Box<dyn Future<Output = Result<u32, TypedInvokeError<std::io::Error>>> + Send + 'a>>
        {
            Box::pin(async move { Ok(1) })
        }
        fn invoke_async_two<'a>(
            _services: &'a FrozenServices,
        ) -> Pin<Box<dyn Future<Output = Result<u32, TypedInvokeError<std::io::Error>>> + Send + 'a>>
        {
            Box::pin(async move { Ok(2) })
        }
        let x = TypedAsyncServiceInvoker::<u32, std::io::Error>(invoke_async_one);
        let x2 = TypedAsyncServiceInvoker::<u32, std::io::Error>(invoke_async_one);
        let y = TypedAsyncServiceInvoker::<u32, std::io::Error>(invoke_async_two);
        assert_eq!(x, x2);
        assert_ne!(x, y);
        assert!(format!("{x:?}").contains("TypedAsyncServiceInvoker"));
    }
}
