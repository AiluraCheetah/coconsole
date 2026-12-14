//! Acceptance tests for the injectable environment snapshot (07.08).
//!
//! Tests inject a fake environment through the public trait instead of
//! touching the process environment; the only process read is the
//! production adapter's own read of a variable that already exists.

mod common;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use coconsole_config::{
    ConfigError, ConfigSource, Environment, EnvironmentMapping, EnvironmentSnapshot,
    EnvironmentSource, ProcessEnvironment, SourceOrigin, Value,
};
use common::{assert_error_redacts_secrets, assert_origin_reporting};

struct FakeInner {
    values: Mutex<BTreeMap<String, OsString>>,
    snapshots_taken: AtomicUsize,
}

/// Test fake backed by mutable in-memory state: each snapshot clones
/// the current map, so mutations after capture must stay invisible to
/// the snapshot already taken. Clones share state, so a test can
/// keep mutating the fake after boxing one clone into a source.
#[derive(Clone)]
struct FakeEnvironment {
    inner: Arc<FakeInner>,
}

impl FakeEnvironment {
    fn new(pairs: &[(&str, &str)]) -> Self {
        Self {
            inner: Arc::new(FakeInner {
                values: Mutex::new(
                    pairs
                        .iter()
                        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned().into()))
                        .collect(),
                ),
                snapshots_taken: AtomicUsize::new(0),
            }),
        }
    }

    fn set(&self, key: &str, value: &str) {
        self.set_value(key, value.to_owned().into());
    }

    fn set_value(&self, key: &str, value: OsString) {
        self.inner
            .values
            .lock()
            .expect("fake lock")
            .insert(key.to_owned(), value);
    }

    fn remove(&self, key: &str) {
        self.inner.values.lock().expect("fake lock").remove(key);
    }

    fn snapshots_taken(&self) -> usize {
        self.inner.snapshots_taken.load(Ordering::SeqCst)
    }
}

impl Environment for FakeEnvironment {
    fn snapshot(&self) -> EnvironmentSnapshot {
        self.inner.snapshots_taken.fetch_add(1, Ordering::SeqCst);
        EnvironmentSnapshot::from_pairs(
            self.inner
                .values
                .lock()
                .expect("fake lock")
                .iter()
                .map(|(key, value)| (key.clone(), value.clone())),
        )
    }
}

fn mappings(pairs: &[(&str, &str)]) -> Vec<EnvironmentMapping> {
    pairs
        .iter()
        .map(|(variable, key)| EnvironmentMapping::new(*variable, *key))
        .collect()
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
    assert_eq!(fake.snapshots_taken(), 1);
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

#[test]
fn environment_source_should_produce_a_document_aligned_with_file_sources() {
    let fake = FakeEnvironment::new(&[
        ("APP_NAME", "demo"),
        ("APP_EMPTY", ""),
        ("UNMAPPED", "ignored"),
    ]);
    let source = EnvironmentSource::new(
        Box::new(fake),
        mappings(&[
            ("APP_NAME", "app.name"),
            ("APP_EMPTY", "app.empty"),
            ("APP_MISSING", "app.missing"),
        ]),
    );

    let document = source.load().expect("environment source loads");

    assert_eq!(document.origin(), &SourceOrigin::new("environment"));
    assert_eq!(
        document.root(),
        &BTreeMap::from([
            ("app.empty".to_owned(), Value::String(String::new())),
            ("app.name".to_owned(), Value::String("demo".to_owned())),
        ])
    );
}

#[test]
fn environment_source_should_report_origin_and_gate_extensions_like_other_sources() {
    let source = EnvironmentSource::with_label(
        "custom-env",
        Box::new(FakeEnvironment::new(&[("APP_NAME", "demo")])),
        mappings(&[("APP_NAME", "app.name")]),
    );

    assert_origin_reporting(&source);
    // No extensions declared (in-memory source): an extensionless
    // path is left to the parser, any extension is rejected.
    source
        .check_extension(Path::new("config"))
        .expect("extensionless path passes the gate");
    let rejected = source
        .check_extension(Path::new("config.toml"))
        .expect_err("extension is rejected before parsing");
    assert_eq!(
        rejected,
        ConfigError::UnsupportedExtension {
            origin: SourceOrigin::new("custom-env"),
            extension: "toml".to_owned(),
            supported: Vec::new(),
        }
    );
}

#[test]
fn environment_source_should_take_one_fresh_snapshot_per_load() {
    let fake = FakeEnvironment::new(&[("APP_NAME", "before")]);
    let source = EnvironmentSource::new(
        Box::new(fake.clone()),
        mappings(&[("APP_NAME", "app.name")]),
    );

    let first = source.load().expect("first load");
    fake.set("APP_NAME", "after");
    let second = source.load().expect("reload");

    assert_eq!(first.root()["app.name"], Value::String("before".to_owned()));
    assert_eq!(second.root()["app.name"], Value::String("after".to_owned()));
    assert_eq!(fake.snapshots_taken(), 2);
}

#[cfg(unix)]
#[test]
fn environment_source_should_fail_a_consulted_non_utf8_value_without_leaking_bytes() {
    use std::os::unix::ffi::OsStringExt;

    let fake = FakeEnvironment::new(&[]);
    let mut offending = vec![0xff_u8];
    offending.extend_from_slice(b"sentinel-secret-value");
    fake.set_value("APP_TOKEN", OsString::from_vec(offending));
    let source = EnvironmentSource::with_label(
        "custom-env",
        Box::new(fake),
        mappings(&[("APP_TOKEN", "secret")]),
    );

    let error = source
        .load()
        .expect_err("consulted non-UTF-8 fails the load");

    assert_eq!(
        error,
        ConfigError::NonUtf8Value {
            origin: SourceOrigin::new("custom-env"),
            variable: "APP_TOKEN".to_owned(),
        }
    );
    assert_error_redacts_secrets(&error, &["sentinel-secret-value"]);
    assert!(error.to_string().contains("APP_TOKEN"));
}

#[cfg(unix)]
#[test]
fn environment_source_should_ignore_unmapped_non_utf8_values() {
    use std::os::unix::ffi::OsStringExt;

    let fake = FakeEnvironment::new(&[("APP_NAME", "demo")]);
    fake.set_value(
        "UNRELATED",
        OsString::from_vec(vec![0xff, b's', b'e', b'c']),
    );
    let source = EnvironmentSource::new(Box::new(fake), mappings(&[("APP_NAME", "app.name")]));

    let document = source.load().expect("unmapped values are never consulted");
    assert_eq!(
        document.root(),
        &BTreeMap::from([("app.name".to_owned(), Value::String("demo".to_owned()))])
    );
}

#[test]
fn environment_source_should_keep_strings_and_let_later_mappings_win() {
    let fake = FakeEnvironment::new(&[
        ("APP_FLAG", "true"),
        ("APP_FIRST", "one"),
        ("APP_SECOND", "two"),
    ]);
    let source = EnvironmentSource::new(
        Box::new(fake),
        mappings(&[
            ("APP_FLAG", "flag"),
            ("APP_FIRST", "key"),
            ("APP_SECOND", "key"),
        ]),
    );

    let document = source.load().expect("environment source loads");
    assert_eq!(document.root()["flag"], Value::String("true".to_owned()));
    assert_eq!(document.root()["key"], Value::String("two".to_owned()));
}

#[test]
fn environment_source_should_load_from_the_process_environment() {
    let source = EnvironmentSource::from_process(Vec::<EnvironmentMapping>::new());

    let document = source.load().expect("process source loads");

    assert_eq!(document.origin(), &SourceOrigin::new("environment"));
    assert!(document.root().is_empty());
}

#[test]
fn environment_mapping_should_convert_from_pairs_without_swapping_roles() {
    let from_refs: EnvironmentMapping = ("APP_NAME", "app.name").into();
    assert_eq!(from_refs.variable(), "APP_NAME");
    assert_eq!(from_refs.key(), "app.name");

    let from_owned: EnvironmentMapping = ("APP_NAME".to_owned(), "app.name".to_owned()).into();
    assert_eq!(from_owned, from_refs);
}
