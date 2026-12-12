//! Shared helpers for this crate's inline unit tests.
//!
//! The inline counterpart of `tests/common` for integration tests:
//! each compilation context has its own support home. Only items used
//! by inline test modules live here.

#![allow(dead_code)]

use std::sync::{Mutex, MutexGuard};

/// Serializes inline tests that manipulate process-wide statics.
/// Poison-tolerant: a panicking holder does not wedge later cases.
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn lock_tests() -> MutexGuard<'static, ()> {
    TEST_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}
