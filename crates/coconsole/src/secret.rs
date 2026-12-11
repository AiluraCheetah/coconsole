//! Typed secret values and the pipeline redaction boundary (#26).
//!
//! The facade owns the mechanism (D21/D23): this module defines the
//! public [`Secret`] wrapper and the internal detection plumbing the
//! single output pipeline consults at its normalization stage, before
//! serialization and before any framework stream write. Core stays
//! free of the mechanism, and 07.21 consumes this same facade
//! mechanism later.

use std::{error::Error, fmt};

use crate::core_contracts::error::CommandError;

use crate::command_output::CommandOutput;
use crate::native_return::{NativeValue, PreservedNative};

/// The one fixed message of a classified typed-secret failure: a
/// `general_failure` (exit 1) carrying no secret bytes, spelled
/// identically in text mode and in the ADR-28 machine document
/// (maintainer-confirmed spelling, 2026-12-11; no new error kind and
/// no ADR-28 schema change).
pub(crate) const SECRET_FAILURE_MESSAGE: &str = "typed secret reached command output";

/// The redacted placeholder a [`Secret`] displays as, never the
/// wrapped value.
const REDACTED_PLACEHOLDER: &str = "<redacted>";

/// Builds the classified failure a typed secret reaching output maps
/// to (D51).
pub(crate) fn secret_failure() -> CommandError {
    CommandError::general(SECRET_FAILURE_MESSAGE)
}

/// Replaces a failure whose error/source chain carries a typed secret
/// with the fixed secret failure; any other failure passes unchanged.
pub(crate) fn replace_secret_failure(error: CommandError) -> CommandError {
    if error_contains_typed_secret(&error) {
        secret_failure()
    } else {
        error
    }
}

/// Whether the error's source chain contains a [`Secret`] value.
///
/// Detection walks the chain looking for the private marker error a
/// `Secret` returns from [`Error::source`]; the concrete source type
/// is known to the facade, so this covers `Secret<T>` for every `T`
/// and wrappers that chain the secret as their source. An error that
/// merely embeds an exposed secret's bytes in its message or
/// `Display` text — without the `Secret` in its source chain — is
/// the documented bypass, not detected here.
pub(crate) fn error_contains_typed_secret(error: &CommandError) -> bool {
    let mut current = error.source();
    while let Some(source) = current {
        if source.downcast_ref::<SecretSourceMarker>().is_some() {
            return true;
        }
        current = source.source();
    }
    false
}

/// A typed secret value (D22/D23, #26).
///
/// Wrap a sensitive value in `Secret` when it flows through a handler
/// result so the single output pipeline can refuse it at the
/// normalization stage — before serialization and before any
/// framework stream write (D23): an invocation whose handler returns
/// a `Secret` (directly, as `Ok(Secret)`, as a preserved custom
/// output carrying one, or as an error source) fails as a classified
/// `general_failure` (exit 1) with the fixed message
/// `typed secret reached command output` and emits no secret bytes
/// on either stream, in text mode and as the one ADR-28 document in
/// machine mode (D51). `Secret<T>` implements [`CommandOutput`] with
/// `JSON_CAPABLE = false`, and its text/JSON rendering, `Display`,
/// and `Debug` never emit the wrapped value.
///
/// This guarantee covers **typed values only** (D22). Documented
/// bypasses — values the framework cannot see as typed secrets —
///
/// - a raw `String` (or any unwrapped value) returned by a handler;
/// - a `Display`-only value not wrapped in `Secret`;
/// - a value unwrapped via [`expose`](Secret::expose) and then
///   formatted, stored in an error message, or embedded by a custom
///   output's rendering or an error's `Display` — including a custom
///   output type that carries a `Secret` but does not declare it
///   through the preservation seam, and a wrapper error that embeds
///   exposed output without the `Secret` in its source chain;
/// - consumer writes that bypass the framework output APIs.
///
/// ```rust
/// use coconsole::{CommandOutput, Secret};
///
/// let secret = Secret::new("hunter2".to_string());
///
/// assert_eq!(secret.expose(), "hunter2");
/// assert!(!<Secret<String> as CommandOutput>::JSON_CAPABLE);
/// assert_eq!(secret.render_text(), None);
/// assert_eq!(secret.render_json(), None);
/// assert!(!format!("{secret}").contains("hunter2"));
/// assert!(!format!("{secret:?}").contains("hunter2"));
/// ```
#[derive(Clone)]
pub struct Secret<T>(T);

impl<T> Secret<T> {
    /// Wraps `value` as a typed secret.
    pub fn new(value: T) -> Self {
        Self(value)
    }

    /// Borrows the wrapped value for legitimate non-output use.
    ///
    /// Anything rendered for output from the exposed value enters
    /// the documented bypass: the pipeline protects the typed
    /// wrapper, not copies made through this accessor.
    pub fn expose(&self) -> &T {
        &self.0
    }
}

impl<T> fmt::Debug for Secret<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

impl<T> fmt::Display for Secret<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED_PLACEHOLDER)
    }
}

impl<T> Error for Secret<T> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&SECRET_SOURCE_MARKER)
    }
}

impl<T> CommandOutput for Secret<T> {
    fn render_text(&self) -> Option<String> {
        None
    }
}

impl<T> NativeValue for Secret<T> {
    const CONTAINS_SECRET: bool = true;

    fn preserved_value(self) -> PreservedNative {
        PreservedNative::Failure(secret_failure())
    }
}

/// Private marker error chained under every [`Secret`] source, so
/// pipeline detection can recognize a secret-typed source for any
/// `T` by downcast (see [`error_contains_typed_secret`]).
#[derive(Debug)]
struct SecretSourceMarker;

static SECRET_SOURCE_MARKER: SecretSourceMarker = SecretSourceMarker;

impl fmt::Display for SecretSourceMarker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED_PLACEHOLDER)
    }
}

impl Error for SecretSourceMarker {}
