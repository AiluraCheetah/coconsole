//! Capturing constructor failures across the erased binding boundary.

use std::cell::Cell;
use std::error::Error;
use std::fmt;

use crate::registry::ResolveError;

/// Constructor failure with its original error retained behind a trait object.
///
/// Generated binding resolvers capture the error through
/// [`ConstructorFailureValue`]: an error that converts into
/// `Box<dyn Error + Send + Sync>` (including `&'static str` and `String`
/// errors) is stored in that form so it can cross the erased and command
/// boundaries as a source, while any other error that converts into
/// `Box<dyn Error>` is retained as-is. Both forms keep the original
/// error inspectable through [`source`](Error::source) at this level;
/// only the `Send + Sync` form can remain a source after erasure, the
/// rest take the erased error's documented message-only fallback.
pub struct ConstructorFailure(ConstructorFailureInner);

enum ConstructorFailureInner {
    SendSync(Box<dyn Error + Send + Sync>),
    Plain(Box<dyn Error>),
}

impl ConstructorFailure {
    /// Captures the error in `Send + Sync` form, retaining it as a source.
    pub(crate) fn from_send_sync(error: Box<dyn Error + Send + Sync>) -> Self {
        Self(ConstructorFailureInner::SendSync(error))
    }

    /// Captures a plain (possibly non-`Send`) error; only its message survives erasure.
    pub(crate) fn from_plain(error: Box<dyn Error>) -> Self {
        Self(ConstructorFailureInner::Plain(error))
    }

    /// The retained error as a `Send + Sync` box, if it was captured in
    /// that form.
    pub(crate) fn into_send_sync_box(self) -> Option<Box<dyn Error + Send + Sync>> {
        match self.0 {
            ConstructorFailureInner::SendSync(error) => Some(error),
            ConstructorFailureInner::Plain(_) => None,
        }
    }

    /// A generic constructor failure with no retained error.
    fn generic() -> Self {
        Self::from_plain(Box::new(std::io::Error::other(
            "constructor returned an error",
        )))
    }
}

impl fmt::Debug for ConstructorFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            ConstructorFailureInner::SendSync(error) => {
                write!(formatter, "ConstructorFailure({error:?})")
            }
            ConstructorFailureInner::Plain(error) => {
                write!(formatter, "ConstructorFailure({error:?})")
            }
        }
    }
}

impl fmt::Display for ConstructorFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            ConstructorFailureInner::SendSync(error) => error.fmt(formatter),
            ConstructorFailureInner::Plain(error) => error.fmt(formatter),
        }
    }
}

impl Error for ConstructorFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.0 {
            ConstructorFailureInner::SendSync(error) => {
                Some(error.as_ref() as &(dyn Error + 'static))
            }
            ConstructorFailureInner::Plain(error) => Some(error.as_ref() as &(dyn Error + 'static)),
        }
    }
}

/// A constructor error awaiting capture as a [`ConstructorFailure`].
///
/// Generated binding resolvers wrap the concrete error in this value at
/// a concrete call site and call `capture_constructor_failure`.
/// Resolution selects the strongest available capture: the by-value
/// [`CaptureConstructorFailure`] method stores errors that convert into
/// `Box<dyn Error + Send + Sync>` in that form, and the inherent method
/// below stores any other error that converts into `Box<dyn Error>`
/// as-is, so trait bindings keep accepting every error type they
/// accepted before. Errors converting into neither form do not compile
/// at the binding declaration, as before.
#[doc(hidden)]
pub struct ConstructorFailureValue<E>(Cell<Option<E>>);

impl<E> ConstructorFailureValue<E> {
    /// Wraps a constructor error for capture as a [`ConstructorFailure`].
    #[doc(hidden)]
    pub fn new(error: E) -> Self {
        Self(Cell::new(Some(error)))
    }
}

impl<E: Into<Box<dyn Error>>> ConstructorFailureValue<E> {
    /// Captures the wrapped error as a plain boxed standard error.
    #[doc(hidden)]
    pub fn capture_constructor_failure(&self) -> ConstructorFailure {
        match self.0.take() {
            Some(error) => ConstructorFailure::from_plain(error.into()),
            None => ConstructorFailure::generic(),
        }
    }
}

/// Captures a constructor error that converts into
/// `Box<dyn Error + Send + Sync>` as a [`ConstructorFailure`].
#[doc(hidden)]
pub trait CaptureConstructorFailure {
    /// Captures the wrapped error, preserving its `Send + Sync` form.
    fn capture_constructor_failure(self) -> ConstructorFailure;
}

impl<E: Into<Box<dyn Error + Send + Sync>>> CaptureConstructorFailure
    for ConstructorFailureValue<E>
{
    fn capture_constructor_failure(self) -> ConstructorFailure {
        match self.0.into_inner() {
            Some(error) => ConstructorFailure::from_send_sync(error.into()),
            None => ConstructorFailure::generic(),
        }
    }
}

/// Trait bindings share the same error variants as concrete resolutions.
pub type TraitResolveError = ResolveError<ConstructorFailure>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructor_failure_preserves_message_source_and_send_sync_form() {
        let send_sync = ConstructorFailure::from_send_sync(Box::new(std::io::Error::other("boom")));
        assert_eq!(format!("{send_sync}"), "boom");
        let debug = format!("{send_sync:?}");
        assert!(debug.contains("ConstructorFailure"), "{debug}");
        assert!(debug.contains("boom"), "{debug}");
        let source = <ConstructorFailure as std::error::Error>::source(&send_sync)
            .expect("send-sync source retained");
        assert_eq!(format!("{source}"), "boom");
        let boxed = send_sync
            .into_send_sync_box()
            .expect("send-sync form converts");
        assert_eq!(boxed.to_string(), "boom");

        let plain = ConstructorFailure::from_plain(Box::new(std::io::Error::other("plain")));
        assert_eq!(format!("{plain}"), "plain");
        let source = <ConstructorFailure as std::error::Error>::source(&plain)
            .expect("plain source retained");
        assert_eq!(format!("{source}"), "plain");
        assert!(plain.into_send_sync_box().is_none());
    }
}
