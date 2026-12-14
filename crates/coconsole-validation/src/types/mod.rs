//! Derivations by primitive subtype.
//!
//! Uniform pattern — every subtype module follows the same
//! shape, so what a file does is determinable from its name:
//!
//! 1. a module doc stating which rule families apply here,
//! 2. `check_*` entry points calling garde rules directly
//!    (`range` for int/float, length modes for string with
//!    `chars` as the default, `simple` for collections) when
//!    the `garde` feature is on, and
//! 3. tests for the subtype only.
//!
//! The cross-type modules (`required`, `matches`, `inner`)
//! mirror garde's like-named rules: they apply by the rule's
//! own trait (`Required` for `Option`, `Matches` cross-field
//! equality, `Inner` per-element), not by subtype spelling.
//!
//! Macro descriptors for the `#[validate(...)]` grammar
//! live in `crate::macro_support::rules` (one descriptor
//! module per subtype here). Recognized incompatible type
//! spellings are rejected at expansion, listing only the
//! compatible validators; unknown/alias types pass through
//! to compiler inference.

pub mod collections;
pub mod float;
pub mod inner;
pub mod int;
pub mod matches;
pub mod required;
pub mod string;
