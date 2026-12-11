//! Erased constructor error capture.
//!
//! [`ErasedConstructorError`] is the failure erased resolution reports:
//! generated erased invokers capture concrete constructor errors through
//! [`ErasedErrorValue`], dependency failures through
//! [`erase_dependency_error`], and the registry converts each boxed
//! payload back into this type preserving the original error as its
//! source where the error type supports it.

use std::sync::Arc;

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

mod construct;
mod erase;

pub use erase::{
    EraseErrorMessage, EraseErrorPayload, ErasedErrorValue, erase_dependency_error, erase_error,
};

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
