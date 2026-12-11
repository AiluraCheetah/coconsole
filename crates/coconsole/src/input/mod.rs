//! Input-side concerns: typed secrets, OS signal bridging, flag
//! rules, and the generated flag binders.

pub(crate) mod flag_bindings;
pub(crate) mod flag_rules;
pub(crate) mod secret;
#[cfg(feature = "signals")]
pub(crate) mod signals;

pub use secret::Secret;
