//! Rule descriptors by type. Each module is a thin
//! descriptor over the shared archetype states in `super`;
//! adding a validation kind is one module here plus one
//! registry line in `super`.

pub mod collections;
pub mod custom;
pub mod float;
pub mod function;
pub mod inner;
pub mod int;
pub mod matches;
pub mod required;
pub mod string;
