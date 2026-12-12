//! Resolution and registration failures.

use crate::registry::graph;
use crate::{ConstructorMode, ServiceLifetime};

/// Error returned when a service cannot be resolved through the frozen registry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResolveError<E> {
    /// No declaration with this name is registered.
    Missing { name: &'static str },
    /// The stored descriptor does not match the requested service/invocation.
    TypeMismatch { name: &'static str },
    /// The service lifetime does not match the requested resolution.
    LifetimeMismatch {
        /// Service whose lifetime mismatched.
        name: &'static str,
        /// Lifetime found on the registered descriptor.
        found: ServiceLifetime,
    },
    /// The service constructor mode does not match the requested invocation.
    ModeMismatch {
        /// Service whose constructor mode mismatched.
        name: &'static str,
        /// Constructor mode found on the registered descriptor.
        found: ConstructorMode,
    },
    /// The declared dependency graph is invalid.
    Graph {
        /// The declared-graph validation failure.
        error: graph::DependencyGraphError,
    },
    /// A dependency of the requested service failed to resolve.
    Dependency(E),
    /// The constructor ran and returned an error; no fallback instance exists.
    Constructor(E),
    /// A caller waiting on an in-progress singleton attempt was cancelled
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

impl<E: core::fmt::Display> core::fmt::Display for ResolveError<E> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Missing { name } => write!(formatter, "service '{name}' is not registered"),
            Self::TypeMismatch { name } => {
                write!(
                    formatter,
                    "service '{name}' does not match the requested type"
                )
            }
            Self::LifetimeMismatch { name, found } => write!(
                formatter,
                "service '{name}' has lifetime {found:?}, which does not match the requested resolution"
            ),
            Self::ModeMismatch { name, found } => write!(
                formatter,
                "service '{name}' has constructor mode {found:?}, which does not match the requested invocation"
            ),
            Self::Graph { error } => {
                write!(formatter, "invalid declared dependency graph: {error}")
            }
            Self::Dependency(error) => write!(formatter, "{error}"),
            Self::Constructor(error) => write!(formatter, "service constructor failed: {error}"),
            Self::Cancelled { name } => write!(
                formatter,
                "service '{name}' resolution was cancelled while waiting for initialization"
            ),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for ResolveError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Dependency(error) | Self::Constructor(error) => Some(error),
            _ => None,
        }
    }
}

/// Error returned when a service descriptor cannot be registered.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceRegistrationError {
    /// The descriptor was created manually instead of by a service attribute.
    NotGenerated {
        /// Rejected declaration name.
        name: &'static str,
    },
    /// A declaration with the same key is already registered.
    Duplicate {
        /// Already-registered declaration name.
        name: &'static str,
    },
    /// An explicit replacement targeted a key that is not registered.
    Missing {
        /// Unregistered replacement target name.
        name: &'static str,
    },
    /// An explicit replacement targeted a generated trait binding rather
    /// than the concrete service that owns it.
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

impl core::fmt::Display for ServiceRegistrationError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotGenerated { name } => write!(formatter, "service '{name}' is not generated"),
            Self::Duplicate { name } => write!(formatter, "service '{name}' is already registered"),
            Self::Missing { name } => write!(formatter, "service '{name}' is not registered"),
            Self::Binding { name } => write!(
                formatter,
                "service '{name}' is a generated trait binding, not a concrete service"
            ),
        }
    }
}

impl std::error::Error for ServiceRegistrationError {}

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
