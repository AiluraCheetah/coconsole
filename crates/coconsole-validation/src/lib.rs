//! Reusable primitive validation rules for Coconsole (#99).
//!
//! This crate is deliberately independent of configuration
//! loading and of command parsing: the same generic, combinable
//! rules serve typed configuration fields and command
//! inputs alike, with one error type. Rule
//! applicability is compiler inference — numeric rules
//! delegate to garde's `range` rule, length rules to its
//! `chars`/`bytes`/`utf16`/`simple` (and `graphemes` behind
//! `unicode`) modes, text and format rules (`ascii`, `ip`,
//! `email`, `url`, ...) to garde through the per-type entry
//! points in [`types`], so aliases resolve exactly like the
//! types they name. Every garde rule has an entry point here:
//! the feature-gated ones (`email`, `url`, `credit-card`,
//! `phone-number`, `pattern`, `unicode`, `rust_decimal`)
//! sit behind features mirroring garde's own names, so
//! default builds stay on garde's minimal tree and `full`
//! opts into all of them. Custom stateful or domain checks implement the
//! [`Validator`] contract instead of free functions. Errors
//! carry the field and a rule message; built-in rules never
//! include the offending value, and custom validators must
//! uphold the same rule for their own messages (see
//! [`Validator`]).
//!
//! The `#[validate(...)]` grammar parsing and code
//! generation live in [`macro_support`] behind the
//! off-by-default `macro-support` feature, so runtime
//! consumers never compile syn/quote; `coconsole-macros`
//! enables that feature and delegates, keeping every piece
//! of validation logic in this crate.

mod error;
mod validator;

#[cfg(feature = "macro-support")]
pub mod macro_support;

pub mod types;

pub use error::ValidationError;
pub use validator::Validator;
