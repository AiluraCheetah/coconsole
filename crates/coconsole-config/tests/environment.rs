//! Acceptance tests for the injectable environment snapshot (07.08).
//!
//! Tests inject a fake environment through the public trait instead of
//! touching the process environment; the only process read is the
//! production adapter's own read of a variable that already exists.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::OsString;

use coconsole_config::{
    ConfigError, Environment, EnvironmentSnapshot, ProcessEnvironment, SourceOrigin,
};

/// Test fake backed by mutable in-memory state: each snapshot clones
/// the current map, so mutations after capture must stay invisible to
/// the snapshot already taken.
struct FakeEnvironment {
    values: RefCell<BTreeMap<String, OsString>>,
    snapshots_taken: Cell<usize>,
}

impl FakeEnvironment {
    fn new(pairs: &[(&str, &str)]) -> Self {
        Self {
            values: RefCell::new(
                pairs
                    .iter()
                    .map(|(key, value)| ((*key).to_owned(), (*value).to_owned().into()))
                    .collect(),
            ),
            snapshots_taken: Cell::new(0),
        }
    }

    fn set(&self, key: &str, value: &str) {
        self.values
            .borrow_mut()
            .insert(key.to_owned(), value.to_owned().into());
    }

    fn remove(&self, key: &str) {
        self.values.borrow_mut().remove(key);
    }
}

impl Environment for FakeEnvironment {
    fn snapshot(&self) -> EnvironmentSnapshot {
        self.snapshots_taken.set(self.snapshots_taken.get() + 1);
        EnvironmentSnapshot::from_pairs(
            self.values
                .borrow()
                .iter()
                .map(|(key, value)| (key.clone(), value.clone())),
        )
    }
}

#[test]
fn fake_environment_should_supply_values_without_touching_process_environment() {
    let fake = FakeEnvironment::new(&[("APP_NAME", "from-fake")]);

    let snapshot = fake.snapshot();

    assert_eq!(snapshot.get("APP_NAME"), Ok(Some("from-fake")));
}

#[test]
fn snapshot_should_keep_captured_values_when_the_provider_mutates_after_capture() {
    let fake = FakeEnvironment::new(&[("APP_NAME", "before"), ("APP_MODE", "on")]);
    let snapshot = fake.snapshot();

    fake.set("APP_NAME", "after");
    fake.remove("APP_MODE");
    fake.set("APP_NEW", "added");

    // One load reads every layer from the same snapshot, taken once:
    // repeated reads within the operation keep seeing the capture.
    assert_eq!(snapshot.get("APP_NAME"), Ok(Some("before")));
    assert_eq!(snapshot.get("APP_NAME"), Ok(Some("before")));
    assert_eq!(snapshot.get("APP_MODE"), Ok(Some("on")));
    assert_eq!(snapshot.get("APP_NEW"), Ok(None));
    assert_eq!(fake.snapshots_taken.get(), 1);
}

#[test]
fn snapshot_should_report_an_absent_key_as_none_so_lower_layers_win() {
    let snapshot = FakeEnvironment::new(&[("APP_NAME", "demo")]).snapshot();

    assert_eq!(snapshot.get("APP_MISSING"), Ok(None));
}

#[test]
fn snapshot_should_report_an_empty_value_as_present_but_empty() {
    let snapshot = FakeEnvironment::new(&[("APP_NAME", "")]).snapshot();

    assert_eq!(snapshot.get("APP_NAME"), Ok(Some("")));
}

#[test]
fn from_pairs_should_let_later_entries_replace_earlier_ones_for_the_same_key() {
    let snapshot = EnvironmentSnapshot::from_pairs([("APP_NAME", "first"), ("APP_NAME", "second")]);

    assert_eq!(snapshot.get("APP_NAME"), Ok(Some("second")));
}

#[test]
fn process_environment_should_read_values_from_the_process() {
    let Some(expected) = std::env::var_os("PATH") else {
        return;
    };
    let Some(expected) = expected.to_str().map(ToOwned::to_owned) else {
        return;
    };

    let snapshot = ProcessEnvironment.snapshot();

    assert_eq!(snapshot.get("PATH"), Ok(Some(expected.as_str())));
}

#[cfg(unix)]
#[test]
fn get_should_fail_without_offending_bytes_when_a_consulted_value_is_not_utf8() {
    use std::os::unix::ffi::OsStringExt;

    let sentinel = b"sentinel-secret-value";
    let mut offending = vec![0xff_u8];
    offending.extend_from_slice(sentinel);
    let snapshot = EnvironmentSnapshot::from_pairs([("APP_TOKEN", OsString::from_vec(offending))]);

    let error = snapshot.get("APP_TOKEN").unwrap_err();

    assert_eq!(
        error,
        ConfigError::NonUtf8Value {
            origin: SourceOrigin::new("environment"),
            variable: "APP_TOKEN".to_owned(),
        }
    );
    assert_eq!(
        error.to_string(),
        "configuration source environment has a non-UTF-8 value in \
         environment variable `APP_TOKEN`"
    );
    assert!(!error.to_string().contains("sentinel"));
    assert!(!format!("{error:?}").contains("sentinel"));
    assert!(!format!("{snapshot:?}").contains("sentinel"));
}

#[cfg(unix)]
#[test]
fn get_should_not_fail_on_non_utf8_values_it_does_not_consult() {
    use std::os::unix::ffi::OsStringExt;

    let snapshot = EnvironmentSnapshot::from_pairs([
        (
            "UNRELATED",
            OsString::from_vec(vec![0xff_u8, b's', b'e', b'c']),
        ),
        ("APP_NAME", OsString::from("demo")),
    ]);

    assert_eq!(snapshot.get("APP_NAME"), Ok(Some("demo")));
}
