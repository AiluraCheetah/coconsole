//! Resolution and registration failures.

use thiserror::Error;

use crate::registry::graph;
use crate::{ConstructorMode, ServiceLifetime};

/// Error returned when a service cannot be resolved through the frozen registry.
#[derive(Clone, Debug, Eq, Error, PartialEq)]
pub enum ResolveError<E> {
    /// No declaration with this name is registered.
    #[error("service '{name}' is not registered")]
    Missing { name: &'static str },
    /// The stored descriptor does not match the requested service/invocation.
    #[error("service '{name}' does not match the requested type")]
    TypeMismatch { name: &'static str },
    /// The service lifetime does not match the requested resolution.
    #[error(
        "service '{name}' has lifetime {found:?}, which does not match the requested resolution"
    )]
    LifetimeMismatch {
        /// Service whose lifetime mismatched.
        name: &'static str,
        /// Lifetime found on the registered descriptor.
        found: ServiceLifetime,
    },
    /// The service constructor mode does not match the requested invocation.
    #[error(
        "service '{name}' has constructor mode {found:?}, which does not match the requested invocation"
    )]
    ModeMismatch {
        /// Service whose constructor mode mismatched.
        name: &'static str,
        /// Constructor mode found on the registered descriptor.
        found: ConstructorMode,
    },
    /// The declared dependency graph is invalid.
    #[error("invalid declared dependency graph: {error}")]
    Graph {
        /// The declared-graph validation failure.
        error: graph::DependencyGraphError,
    },
    /// A dependency of the requested service failed to resolve.
    #[error("{0}")]
    Dependency(#[source] E),
    /// The constructor ran and returned an error; no fallback instance exists.
    #[error("service constructor failed: {0}")]
    Constructor(#[source] E),
    /// A caller waiting on an in-progress singleton attempt was cancelled
    #[error("service '{name}' resolution was cancelled while waiting for initialization")]
    Cancelled { name: &'static str },
}

impl<E> ResolveError<E> {
    /// Maps only the constructor/dependency payload, leaving the
    /// resolution variant (and its name) unchanged.
    #[doc(hidden)]
    pub fn map_constructor<F>(self, map: impl FnOnce(E) -> F) -> ResolveError<F> {
        match self {
            Self::Missing { name } => ResolveError::Missing { name },
            Self::TypeMismatch { name } => ResolveError::TypeMismatch { name },
            Self::LifetimeMismatch { name, found } => {
                ResolveError::LifetimeMismatch { name, found }
            }
            Self::ModeMismatch { name, found } => ResolveError::ModeMismatch { name, found },
            Self::Graph { error } => ResolveError::Graph { error },
            Self::Dependency(error) => ResolveError::Dependency(map(error)),
            Self::Constructor(error) => ResolveError::Constructor(map(error)),
            Self::Cancelled { name } => ResolveError::Cancelled { name },
        }
    }
}

/// Error returned when a service descriptor cannot be registered.
#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum ServiceRegistrationError {
    /// The descriptor was created manually instead of by a service attribute.
    #[error("service '{name}' is not generated")]
    NotGenerated {
        /// Rejected declaration name.
        name: &'static str,
    },
    /// A declaration with the same key is already registered.
    #[error("service '{name}' is already registered")]
    Duplicate {
        /// Already-registered declaration name.
        name: &'static str,
    },
    /// An explicit replacement targeted a key that is not registered.
    #[error("service '{name}' is not registered")]
    Missing {
        /// Unregistered replacement target name.
        name: &'static str,
    },
    /// An explicit replacement targeted a generated trait binding rather
    /// than the concrete service that owns it.
    #[error("service '{name}' is a generated trait binding, not a concrete service")]
    Binding {
        /// Binding key that was targeted instead of its concrete service.
        name: &'static str,
    },
}

impl ServiceRegistrationError {
    /// Name of the rejected service declaration.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::NotGenerated { name }
            | Self::Duplicate { name }
            | Self::Missing { name }
            | Self::Binding { name } => name,
        }
    }
}

/// Alias for the registration/replacement error type.
pub type ServiceReplacementError = ServiceRegistrationError;

#[cfg(test)]
mod tests {
    use super::*;

    // The waiter-cancellation variant has no synchronous trigger yet; pin
    // its rendered contract here for the async plumbing to inherit.
    #[test]
    fn cancelled_display_names_the_service_and_has_no_source() {
        use std::error::Error as _;

        let waiter: ResolveError<crate::ErasedConstructorError> =
            ResolveError::Cancelled { name: "cache" };
        assert_eq!(
            format!("{waiter}"),
            "service 'cache' resolution was cancelled while waiting for initialization"
        );
        assert!(waiter.source().is_none());
    }
}
