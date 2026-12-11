//! Macro-emitted trait bindings and the constructor-failure capture they
//! rely on. [`failure`] owns the typed failure value; [`generated`] owns
//! the generated alias declarations and erased resolvers.
//!
//! Public names are re-exported from the crate root in `lib.rs`.

pub(crate) mod failure;
pub(crate) mod generated;
