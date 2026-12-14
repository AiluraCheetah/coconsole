//! Reusable primitive validation rules for Coconsole (#99).
//!
//! This crate is deliberately independent of configuration
//! loading and of command parsing: the same generic, combinable
//! rules serve typed configuration fields today and
//! command-input fields later, with one error type. Rule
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
//! carry the field and a static message, never the offending
//! value.
//!
//! This crate is runtime-only: the `#[validate(...)]`
//! grammar parsing and code generation live in
//! `coconsole-macros` (its `validate` module), which
//! generates calls to the [`types`] entry points here, so
//! any consumer — configuration today, command input
//! later — validates through the same rules and the same
//! [`ValidationError`], with no config dependency.

mod error;
mod validator;

pub mod types;

pub use error::ValidationError;
pub use validator::Validator;
