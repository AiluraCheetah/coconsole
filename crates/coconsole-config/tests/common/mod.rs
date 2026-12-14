//! Conformance kit shared by this crate's integration tests (07.04).
//!
//! Each integration test file is its own crate, so the generic checks
//! an external adapter author needs live here and are pulled in with
//! `mod common;`. The checks are written against the public contract
//! only (`ConfigSource`, `SourceDocument`, `ConfigError`): point them
//! at any adapter — in this crate or a downstream one — to validate
//! origin reporting, load shape, and error redaction without
//! modifying `coconsole-config`. Copy this module into a downstream
//! crate's `tests/common/` and call the `assert_*` helpers with that
//! crate's adapter type.

#![allow(dead_code, unused_imports)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use coconsole_config::{ConfigError, ConfigSource};

static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A unique scratch directory under the system temp dir, removed on
/// drop. Test files are written as real files (07.04 adapters read
/// real files), never into the worktree.
pub struct TestDir {
    path: PathBuf,
}

impl TestDir {
    /// Creates a fresh empty directory namespaced by `test_name`.
    pub fn new(test_name: &str) -> Self {
        let serial = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let safe_name: String = test_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        let path = std::env::temp_dir().join(format!(
            "coconsole-config-{safe_name}-{}-{serial}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create test scratch directory");
        Self { path }
    }

    /// Writes `contents` to `name` inside the scratch directory and
    /// returns the full path.
    pub fn write(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.path.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create test file parent directory");
        }
        fs::write(&path, contents).expect("write test config file");
        path
    }

    /// The scratch directory path.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ignored = fs::remove_dir_all(&self.path);
    }
}

/// Conformance check: a loaded document carries the source's origin.
pub fn assert_origin_reporting(source: &dyn ConfigSource) {
    let document = source.load().expect("source loads its document");
    assert_eq!(
        document.origin(),
        &source.origin(),
        "document origin must be the winning source origin"
    );
}

/// Conformance check: neither the rendered nor the debug form of an
/// error may contain any of the given secret byte strings, wherever
/// the error came from.
pub fn assert_error_redacts_secrets(error: &ConfigError, secrets: &[&str]) {
    let rendered = error.to_string();
    let debugged = format!("{error:?}");
    for secret in secrets {
        assert!(
            !rendered.contains(secret),
            "error display must not contain secret bytes: {rendered}"
        );
        assert!(
            !debugged.contains(secret),
            "error debug must not contain secret bytes: {debugged}"
        );
    }
}

/// Conformance check: the pre-parse extension gate accepts a
/// supported extension, rejects an unsupported one, and accepts a
/// path without an extension (the parser alone decides there).
pub fn assert_extension_gate(
    source: &dyn ConfigSource,
    supported_path: &Path,
    unsupported_path: &Path,
    extensionless_path: &Path,
) {
    source
        .check_extension(supported_path)
        .expect("supported extension passes the gate");
    let rejected = source
        .check_extension(unsupported_path)
        .expect_err("unsupported extension is rejected before parsing");
    assert!(
        matches!(rejected, ConfigError::UnsupportedExtension { .. }),
        "unsupported extension must fail as UnsupportedExtension, got {rejected:?}"
    );
    source
        .check_extension(extensionless_path)
        .expect("extensionless path is left to the parser");
}
