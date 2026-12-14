//! Injectable environment snapshot (07.08).
//!
//! Configuration loading and manual reload both read environment
//! values through this interface: each load/reload operation takes
//! exactly one snapshot from an [`Environment`] source and reads
//! every consulted variable from that snapshot, so mutating the
//! source after capture cannot change results within the operation,
//! while the next operation takes a fresh snapshot and sees the
//! mutation.
//!
//! The decided per-key semantics are:
//!
//! - absent variable: not present ([`None`]), so a lower-precedence
//!   layer wins;
//! - present but empty: present ([`Some`]`("")`), coerced by the
//!   caller's rules, never treated as absent;
//! - present but not valid UTF-8: a [`ConfigError`] load error
//!   whose diagnostic carries no offending bytes.
//!
//! Values are captured as owned OS strings and converted to text
//! only when a key is consulted, so a non-UTF-8 variable the load
//! never consults (an unrelated process variable, say) cannot fail
//! it. Variable naming and coercion of the returned text are the
//! caller's rules (07.09), not this module's.
//!
//! Names are stored and consulted exactly as captured. Windows
//! matches environment names case-insensitively while preserving
//! the stored casing (conventionally `Path`), so a lookup must
//! use the stored casing here; canonicalizing names against
//! declared field paths is the 07.09 naming layer's duty
//! (ADR-33 duty 4), and it must preserve exact-name overrides.
//!
//! [`EnvironmentSource`](crate::EnvironmentSource) exposes these
//! reads through the [`ConfigSource`](crate::ConfigSource)
//! contract, so the environment enters the loader as a
//! [`SourceDocument`](crate::SourceDocument) exactly like a
//! configuration file adapter's document.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;

use crate::error::ConfigError;
use crate::source::SourceOrigin;

/// A source of environment values that can be snapshotted once per
/// load/reload operation.
///
/// Production composition uses [`ProcessEnvironment`]; tests inject
/// a fake implementing this trait and never touch the process
/// environment. Implementations only capture: the decided error
/// semantics surface when the snapshot is read, identically for
/// loading and for reload.
pub trait Environment: Send + Sync {
    /// Captures the source's current values into an immutable
    /// snapshot. Later changes to the source do not affect the
    /// returned snapshot.
    fn snapshot(&self) -> EnvironmentSnapshot;
}

/// The production environment source: reads `std::env`.
///
/// This is the only constructor path that reads process globals,
/// and it reads them exactly once per [`snapshot`](Environment::snapshot)
/// call. Variable names that are not valid UTF-8 are not captured:
/// configuration keys are text, so such a variable can never be
/// consulted by name.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ProcessEnvironment;

impl Environment for ProcessEnvironment {
    fn snapshot(&self) -> EnvironmentSnapshot {
        let mut values = BTreeMap::new();
        for (key, value) in std::env::vars_os() {
            // A variable name that is not valid UTF-8 can never be
            // named by a configuration key (keys are text), so it is
            // skipped rather than failing every load; consulted
            // *values* that are not valid UTF-8 still error in
            // `get`, per the 07.08 contract.
            if let Ok(key) = key.into_string() {
                values.insert(key, value);
            }
        }
        EnvironmentSnapshot { values }
    }
}

/// An immutable capture of environment values, taken once per
/// load/reload operation and read by every layer of that operation.
///
/// Values are owned OS strings captured at snapshot time; reading
/// never reaches back into the source. The [`Debug`] output lists
/// variable names only, never values, which may be secrets.
#[derive(Clone, Eq, PartialEq)]
pub struct EnvironmentSnapshot {
    values: BTreeMap<String, OsString>,
}

impl EnvironmentSnapshot {
    /// Builds a snapshot from explicit key/value pairs: the fake a
    /// test or support harness injects instead of reading the
    /// process environment.
    ///
    /// When a key appears more than once, the later entry replaces
    /// the earlier one. Values are stored as given, so a non-UTF-8
    /// value errors only if that key is later consulted with
    /// [`get`](Self::get).
    ///
    /// # Examples
    ///
    /// ```
    /// use coconsole_config::EnvironmentSnapshot;
    ///
    /// let snapshot = EnvironmentSnapshot::from_pairs([("APP_NAME", "demo")]);
    ///
    /// assert_eq!(snapshot.get("APP_NAME").unwrap(), Some("demo"));
    /// assert_eq!(snapshot.get("APP_MISSING").unwrap(), None);
    /// ```
    pub fn from_pairs<K, V, I>(pairs: I) -> Self
    where
        K: Into<String>,
        V: Into<OsString>,
        I: IntoIterator<Item = (K, V)>,
    {
        Self {
            values: pairs
                .into_iter()
                .map(|(key, value)| (key.into(), value.into()))
                .collect(),
        }
    }

    /// Reads one consulted variable by exact name.
    ///
    /// Returns [`None`] when the variable is absent from the
    /// snapshot, [`Some`] with the value when it is present
    /// (including present-but-empty), and an error when the value
    /// is present but not valid UTF-8.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::NonUtf8Value`] when the consulted
    /// value is not valid UTF-8. The error carries the variable
    /// name only, never the offending bytes.
    pub fn get(&self, key: &str) -> Result<Option<&str>, ConfigError> {
        let Some(value) = self.values.get(key) else {
            return Ok(None);
        };
        // Reads from a snapshot belong to the environment layer, so
        // the error is stamped with that origin here; the 07.09
        // adapter propagates it unchanged as its load error.
        value
            .to_str()
            .map(Some)
            .ok_or_else(|| ConfigError::NonUtf8Value {
                origin: SourceOrigin::new("environment"),
                variable: key.to_owned(),
            })
    }
}

impl fmt::Debug for EnvironmentSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EnvironmentSnapshot")
            .field("keys", &self.values.keys().collect::<Vec<_>>())
            .finish()
    }
}
