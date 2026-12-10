//! Erased constructor error capture.
//!
//! [`ErasedConstructorError`] is the failure erased resolution reports:
//! generated erased invokers capture concrete constructor errors through
//! [`ErasedErrorValue`], dependency failures through
//! [`erase_dependency_error`], and the registry converts each boxed
//! payload back into this type preserving the original error as its
//! source where the error type supports it.

use std::sync::Arc;

use crate::{ResolveError, binding};

/// Constructor failure carried across erased resolution.
///
/// The user-facing message is captured as text when the erased invoker
/// reports its boxed payload, so the message a caller renders is the same
/// one the concrete error produced. Where the reported error converts
/// into `Box<dyn std::error::Error + Send + Sync>` — every
/// `std::error::Error + Send + Sync + 'static` error, a boxed error
/// itself, and string errors — the original error is also
/// retained as this error's [`source`](std::error::Error::source), keeping
/// its own source chain inspectable after erasure: erased resolution never
/// names the concrete error type in its public signatures, but callers can
/// still walk and downcast the preserved source. Ownership stays safe
/// because the source is boxed behind `Arc<dyn Error + Send + Sync>`,
/// which also keeps this error `Send + Sync` (and cheaply `Clone`), so
/// erased resolution results can cross threads like the typed ones.
///
/// Message-only fallback: payloads that carry no `Send + Sync` error —
/// string and `&'static str` payloads, `Display`-only errors (including
/// errors that are not `Send + Sync`), boxed errors without the
/// `Send + Sync` markers, and payloads whose type provides neither
/// `Display` nor `Error` — keep only their text (the generic
/// "constructor returned an error" when there is no `Display`) and report
/// no source. Typed resolution preserves the concrete error type
/// unchanged regardless of these bounds.
#[derive(Clone)]
pub struct ErasedConstructorError {
    message: String,
    source: Option<Arc<dyn std::error::Error + Send + Sync>>,
    source_messages: Vec<String>,
}

impl core::fmt::Debug for ErasedConstructorError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(self, formatter)
    }
}

impl PartialEq for ErasedConstructorError {
    fn eq(&self, other: &Self) -> bool {
        self.message == other.message && self.source_messages == other.source_messages
    }
}

impl Eq for ErasedConstructorError {}

fn source_chain_messages(source: &Option<Arc<dyn std::error::Error + Send + Sync>>) -> Vec<String> {
    let mut messages = Vec::new();
    let mut current: Option<&(dyn std::error::Error + 'static)> =
        source.as_ref().map(|source| &**source as _);
    while let Some(cause) = current {
        messages.push(format!("{cause}"));
        current = cause.source();
    }
    messages
}

impl ErasedConstructorError {
    pub(crate) fn new(payload: Box<dyn core::any::Any>) -> Self {
        if let Some(message) = payload.downcast_ref::<String>() {
            return Self::from_message(message.clone());
        }
        if let Some(message) = payload.downcast_ref::<&'static str>() {
            return Self::from_message((*message).to_owned());
        }
        if payload.downcast_ref::<Self>().is_some() {
            return match payload.downcast::<Self>() {
                Ok(erased) => *erased,
                Err(_) => Self::from_message("constructor returned an error".to_owned()),
            };
        }
        if payload.downcast_ref::<ErasedDependencyFailure>().is_some() {
            return match payload.downcast::<ErasedDependencyFailure>() {
                Ok(wrapper) => {
                    let message = format!("{wrapper}");
                    let source: Arc<dyn std::error::Error + Send + Sync> =
                        Arc::from(Box::new(*wrapper) as Box<dyn std::error::Error + Send + Sync>);
                    let source_messages = source_chain_messages(&Some(Arc::clone(&source)));
                    Self {
                        message,
                        source: Some(source),
                        source_messages,
                    }
                }
                Err(_) => Self::from_message("constructor returned an error".to_owned()),
            };
        }
        if payload
            .downcast_ref::<binding::ConstructorFailure>()
            .is_some()
        {
            return match payload.downcast::<binding::ConstructorFailure>() {
                Ok(failure) => Self::from_constructor_failure(*failure),
                Err(_) => Self::from_message("constructor returned an error".to_owned()),
            };
        }
        if payload
            .downcast_ref::<Box<dyn std::error::Error + Send + Sync>>()
            .is_some()
        {
            return match payload.downcast::<Box<dyn std::error::Error + Send + Sync>>() {
                Ok(error) => Self::from_source(*error),
                Err(_) => Self::from_message("constructor returned an error".to_owned()),
            };
        }
        if payload
            .downcast_ref::<Box<Box<dyn std::error::Error + Send + Sync>>>()
            .is_some()
        {
            // A constructor may itself return `Box<dyn Error + Send + Sync>`
            // as its error type; the erased invoker boxes that value once
            // more, so unwrap both layers to reach the error.
            return match payload.downcast::<Box<Box<dyn std::error::Error + Send + Sync>>>() {
                Ok(error) => Self::from_source(**error),
                Err(_) => Self::from_message("constructor returned an error".to_owned()),
            };
        }
        if let Some(error) = payload.downcast_ref::<Box<dyn std::error::Error>>() {
            return Self::from_message(format!("{error}"));
        }
        if let Some(error) = payload.downcast_ref::<Box<Box<dyn std::error::Error>>>() {
            return Self::from_message(format!("{error}"));
        }
        Self::from_message("constructor returned an error".to_owned())
    }

    pub(crate) fn from_message(message: String) -> Self {
        Self {
            message,
            source: None,
            source_messages: Vec::new(),
        }
    }

    pub(crate) fn from_source(source: Box<dyn std::error::Error + Send + Sync>) -> Self {
        let message = format!("{source}");
        let source: Arc<dyn std::error::Error + Send + Sync> = Arc::from(source);
        let source_messages = source_chain_messages(&Some(Arc::clone(&source)));
        Self {
            message,
            source: Some(source),
            source_messages,
        }
    }

    pub(crate) fn from_constructor_failure(failure: binding::ConstructorFailure) -> Self {
        let message = format!("{failure}");
        match failure.into_send_sync_box() {
            Some(source) => {
                let source: Arc<dyn std::error::Error + Send + Sync> = Arc::from(source);
                let source_messages = source_chain_messages(&Some(Arc::clone(&source)));
                Self {
                    message,
                    source: Some(source),
                    source_messages,
                }
            }
            // The retained error is not `Send + Sync`, so it cannot cross
            // the erased boundary as a source; keep only its message.
            None => Self::from_message(message),
        }
    }
}

impl core::fmt::Display for ErasedConstructorError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for ErasedConstructorError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_ref()
            .map(|source| &**source as &(dyn std::error::Error + 'static))
    }
}

/// Dependency failure carried inside an erased payload.
///
/// Generated erased invokers route a failed dependency resolution through
/// [`erase_dependency_error`], so the payload keeps the failing dependency
/// key and the whole resolution failure as its source instead of reducing
/// it to its rendered message. The `Display` rendering matches the typed
/// adapter's `dependency '<name>': <error>` attribution exactly.
#[derive(Debug)]
struct ErasedDependencyFailure {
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
    /// Captures the `Display` message of the wrapped error.
    #[doc(hidden)]
    pub fn erase_error_message(&self) -> String {
        format!("{}", self.0)
    }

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
    /// Captures the erased message for the wrapped error.
    fn erase_error_message(&self) -> String;

    /// Captures the generic erased payload for the wrapped error.
    fn erase_error_payload(&self) -> Box<dyn core::any::Any> {
        Box::new("constructor returned an error".to_owned())
    }
}

impl<E> EraseErrorMessage for ErasedErrorValue<E> {
    fn erase_error_message(&self) -> String {
        "constructor returned an error".to_owned()
    }
}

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
///   inherent message method on [`ErasedErrorValue`], the documented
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
    use std::sync::Arc;

    #[derive(Debug)]
    struct Inner;

    impl core::fmt::Display for Inner {
        fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            formatter.write_str("inner")
        }
    }

    impl std::error::Error for Inner {}

    #[derive(Debug)]
    struct Outer;

    impl core::fmt::Display for Outer {
        fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            formatter.write_str("outer")
        }
    }

    impl std::error::Error for Outer {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            static INNER: Inner = Inner;
            Some(&INNER)
        }
    }

    struct NoDisplay;

    #[test]
    fn source_chain_messages_follow_the_whole_chain() {
        let source: Option<Arc<dyn std::error::Error + Send + Sync>> = Some(Arc::new(Outer));
        assert_eq!(
            source_chain_messages(&source),
            vec!["outer".to_string(), "inner".to_string()]
        );
        assert!(source_chain_messages(&None).is_empty());
    }

    #[test]
    fn erased_error_value_message_paths_are_exact() {
        let displayed = ErasedErrorValue(std::io::Error::other("boom"));
        assert_eq!(displayed.erase_error_message(), "boom");

        let nondisplayed = ErasedErrorValue(NoDisplay);
        assert_eq!(
            nondisplayed.erase_error_message(),
            "constructor returned an error"
        );

        let erased = ErasedConstructorError::new(Box::new("boom".to_string()));
        assert_eq!(format!("{erased}"), "boom");
        assert_eq!(format!("{erased:?}"), "boom");
    }
}
