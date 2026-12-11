//! Erasure entry points: turning typed errors into boxed payloads.

use crate::registry::ResolveError;

use super::ErasedConstructorError;

/// Dependency failure carried inside an erased payload; renders as
/// `dependency '<name>': <error>`, matching the typed adapter.
#[derive(Debug)]
pub(super) struct ErasedDependencyFailure {
    /// Failing dependency name.
    name: &'static str,
    /// The resolution failure that reached the dependency.
    error: ResolveError<ErasedConstructorError>,
}

impl core::fmt::Display for ErasedDependencyFailure {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "dependency '{}': {}", self.name, self.error)
    }
}

impl std::error::Error for ErasedDependencyFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error as &(dyn std::error::Error + 'static))
    }
}

/// Boxes a failed dependency resolution for erased transport, preserving
/// the dependency key and the resolution failure as source.
#[doc(hidden)]
pub fn erase_dependency_error(
    name: &'static str,
    error: ResolveError<ErasedConstructorError>,
) -> Box<dyn core::any::Any> {
    Box::new(ErasedDependencyFailure { name, error })
}

/// Boxes a failure's `Display` message for erased transport (message-only
/// fallback; no source survives).
#[doc(hidden)]
pub fn erase_error<E: core::fmt::Display>(error: E) -> Box<dyn core::any::Any> {
    Box::new(format!("{error}"))
}

/// A constructor error awaiting erased message capture: its `Display`
/// message when available, else a generic message. Neither path requires
/// `Display`/`Error` bounds to compile.
#[doc(hidden)]
pub struct ErasedErrorValue<E>(pub E);

impl<E: core::fmt::Display> ErasedErrorValue<E> {
    /// Captures the `Display` message of the wrapped error as an erased
    /// payload. Inherent methods resolve before the trait fallbacks in
    /// [`EraseErrorPayload`], so an error that is not a preserved
    /// `Error + Send + Sync` falls back to this message-only payload.
    #[doc(hidden)]
    pub fn erase_error_payload(&self) -> Box<dyn core::any::Any> {
        Box::new(format!("{}", self.0))
    }
}

/// Fallback message capture for errors without `Display`.
#[doc(hidden)]
pub trait EraseErrorMessage {
    /// Captures the generic erased payload for the wrapped error.
    fn erase_error_payload(&self) -> Box<dyn core::any::Any> {
        Box::new("constructor returned an error".to_owned())
    }
}

impl<E> EraseErrorMessage for ErasedErrorValue<E> {}

/// Captures the erased payload of the wrapped constructor error.
///
/// Generated invokers call this at a concrete call site. Capture picks
/// the strongest available form, in order: boxed as
/// `Box<dyn Error + Send + Sync>` (preserving the source chain), else
/// the `Display` message-only payload, else the generic
/// [`EraseErrorMessage`] payload. No `Display`/`Error` bound is ever
/// required to compile.
#[doc(hidden)]
pub trait EraseErrorPayload {
    /// Captures the erased payload of the wrapped error.
    fn erase_error_payload(self) -> Box<dyn core::any::Any>;
}

impl<E: Into<Box<dyn std::error::Error + Send + Sync>>> EraseErrorPayload for ErasedErrorValue<E> {
    fn erase_error_payload(self) -> Box<dyn core::any::Any> {
        let boxed: Box<dyn std::error::Error + Send + Sync> = self.0.into();
        Box::new(boxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoDisplay;

    #[test]
    fn erased_error_value_message_paths_are_exact() {
        let displayed = ErasedErrorValue(std::io::Error::other("boom"));
        assert_eq!(
            displayed
                .erase_error_payload()
                .downcast::<Box<dyn std::error::Error + Send + Sync>>()
                .unwrap()
                .to_string(),
            "boom"
        );

        let nondisplayed = ErasedErrorValue(NoDisplay);
        assert_eq!(
            nondisplayed
                .erase_error_payload()
                .downcast::<String>()
                .unwrap()
                .as_str(),
            "constructor returned an error"
        );

        let erased = ErasedConstructorError::new(Box::new("boom".to_string()));
        assert_eq!(format!("{erased}"), "boom");
        assert_eq!(format!("{erased:?}"), "boom");
    }
}
