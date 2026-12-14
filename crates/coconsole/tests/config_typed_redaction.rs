//! Redaction probes (07.02, #103): rebuilt ADR-33 extraction errors never
//! leak values, in Display and Debug, for secret-classified fields.

use std::collections::BTreeMap;

use coconsole_config::{
    DeserializeError, SourceDocument, SourceOrigin, Value, from_document, from_value,
};
use serde::{Deserialize, Serialize};

const SENTINEL: &str = "SENTINEL-SECRET-9f3a";

fn document(root: BTreeMap<String, Value>) -> SourceDocument {
    SourceDocument::new(SourceOrigin::new("project"), root)
}

fn table(entries: &[(&str, Value)]) -> Value {
    Value::Table(
        entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect(),
    )
}

fn check_redacted<T: std::fmt::Debug>(result: Result<T, DeserializeError>, case: &str) {
    let error = result.expect_err(case);
    let shown = error.to_string();
    let debugged = format!("{error:?}");
    assert!(
        !shown.contains(SENTINEL),
        "[{case}] Display leaked sentinel: {shown}"
    );
    assert!(
        !debugged.contains(SENTINEL),
        "[{case}] Debug leaked sentinel: {debugged}"
    );
}

#[derive(coconsole::Config, Debug, PartialEq, Serialize, Deserialize)]
struct SecretToken {
    #[secret]
    token: u16,
}

#[derive(coconsole::Config, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictSecret {
    name: String,
    #[secret]
    password: String,
}

#[derive(coconsole::Config, Debug, PartialEq, Serialize, Deserialize)]
struct RequiredSecret {
    host: String,
    #[secret]
    password: String,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
enum Mode {
    Auto,
    Fixed(u16),
}

#[derive(coconsole::Config, Debug, PartialEq, Serialize, Deserialize)]
struct SecretModeConfig {
    #[secret]
    mode: Mode,
}

#[test]
fn wrong_type_sentinel_string_into_numeric_secret_field() {
    let doc = document(BTreeMap::from([(
        "token".to_owned(),
        Value::String(SENTINEL.to_owned()),
    )]));
    check_redacted(from_document::<SecretToken>(&doc), "wrong-type document");
    check_redacted(
        from_value::<SecretToken>(table(&[("token", Value::String(SENTINEL.to_owned()))])),
        "wrong-type value",
    );
}

#[test]
fn strict_unknown_field_with_secret_present() {
    let doc = document(BTreeMap::from([
        ("name".to_owned(), Value::String("app".to_owned())),
        ("password".to_owned(), Value::String(SENTINEL.to_owned())),
        ("bogus".to_owned(), Value::Int(1)),
    ]));
    check_redacted(from_document::<StrictSecret>(&doc), "strict unknown");
}

#[test]
fn missing_required_with_secret_present() {
    let doc = document(BTreeMap::from([(
        "password".to_owned(),
        Value::String(SENTINEL.to_owned()),
    )]));
    check_redacted(from_document::<RequiredSecret>(&doc), "missing required");
}

#[test]
fn unknown_enum_variant_with_sentinel() {
    let doc = document(BTreeMap::from([(
        "mode".to_owned(),
        Value::String(SENTINEL.to_owned()),
    )]));
    check_redacted(from_document::<SecretModeConfig>(&doc), "unknown variant");
}

#[test]
fn integer_overflow_u16_never_shows_digits() {
    let doc = document(BTreeMap::from([("token".to_owned(), Value::Int(70_000))]));
    let error = from_document::<SecretToken>(&doc).expect_err("u16 overflow");
    let shown = error.to_string();
    let debugged = format!("{error:?}");
    assert!(
        !shown.contains("70000"),
        "[overflow] Display leaked digits: {shown}"
    );
    assert!(
        !debugged.contains("70000"),
        "[overflow] Debug leaked digits: {debugged}"
    );
}
