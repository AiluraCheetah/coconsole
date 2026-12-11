//! Erasure entry points: turning typed errors into boxed payloads.

use crate::registry::ResolveError;

use super::ErasedConstructorError;

/// Dependency failure carried inside an erased payload.
///
/// Generated erased invokers route a failed dependency resolution through
/// [`erase_dependency_error`], so the payload keeps the failing dependency
/// key and the whole resolution failure as its source instead of reducing
/// it to its rendered message. The `Display` rendering matches the typed
/// adapter's `dependency '<name>': <error>` attribution exactly.
#[derive(Debug)]
pub(super) struct ErasedDependencyFailure {
    name: &'static str,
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

/// Boxes a failed dependency resolution for erased transport.
///
/// Generated erased invokers route dependency failures through here so the
/// erased payload preserves the dependency key and the resolution failure
/// (including any constructor error source) instead of keeping only the
/// rendered message.
#[doc(hidden)]
pub fn erase_dependency_error(
    name: &'static str,
    error: ResolveError<ErasedConstructorError>,
) -> Box<dyn core::any::Any> {
    Box::new(ErasedDependencyFailure { name, error })
}

/// Boxes a failure's `Display` message for erased transport.
///
/// This is the message-only fallback for manual erased invokers: the
/// payload carries only the rendered text, so no source survives.
/// Generated erased invokers do not use this path for constructor or
/// dependency failures; they preserve the source where the error type
/// supports it (see [`ErasedConstructorError`]). Typed resolution never
/// uses this path and preserves the concrete error type.
#[doc(hidden)]
pub fn erase_error<E: core::fmt::Display>(error: E) -> Box<dyn core::any::Any> {
    Box::new(format!("{error}"))
}

/// A constructor error awaiting erased message capture.
///
/// Generated erased invokers wrap the concrete error in this value at a
/// concrete call site: when the error implements `Display`, the inherent
/// specialized method wins and preserves its message; otherwise the
/// trait fallback below yields a generic message. Neither path requires
/// the error to implement `Display` (or `Error`) to compile, so typed
/// declarations keep accepting any error type.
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
/// Generated erased invokers call `erase_error_payload` at a concrete
/// call site, where the error type is known but its trait bounds are
/// not. Resolution selects the strongest available capture:
///
/// - an error converting into `Box<dyn Error + Send + Sync>` (every
///   `Error + Send + Sync + 'static` error, a boxed error itself, and
///   string errors) is boxed that way by this by-value trait method,
///   preserving it (and its own source chain) as the erased error's
///   source;
/// - otherwise, an error implementing `Display` resolves to the
///   inherent payload method on [`ErasedErrorValue`], the documented
///   message-only fallback;
/// - otherwise, the [`EraseErrorMessage`] fallback captures a generic
///   message payload.
///
/// No path requires the error to implement `Display` (or `Error`) to
/// compile, so declarations keep accepting any error type.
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
