//! Private intermediary for `coconsole-core` contracts.
//!
//! Internal facade modules import core types through this module instead of
//! deep `coconsole_core::…` paths, so a reorganisation inside the core crate
//! touches this file rather than every facade module. The public surface in
//! `lib.rs` is unchanged: public re-exports and the hidden generated-code
//! ABI stay there, while internal organisation stays here.
//!
//! The architecture checker enforces this boundary: outside `lib.rs`, this
//! module is the only facade file allowed to name `coconsole_core::`.

pub(crate) use coconsole_core::ApplicationIdentity;

pub(crate) use coconsole_core::{capability, command, error, lifecycle, metadata, outcome};
