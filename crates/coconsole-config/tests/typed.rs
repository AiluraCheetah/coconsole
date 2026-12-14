//! Typed neutral-tree contract tests (07.02, #103): consumer structs
//! deserialize from the 07.04 neutral tree, round-trip through it,
//! ignore unknown fields by default, reject them under the opt-in
//! strict declaration, and never leak values through diagnostics.

use std::collections::BTreeMap;

use coconsole_config::{
    DeserializeError, SourceDocument, SourceOrigin, Value, from_document, from_value, to_value,
};
use serde::{Deserialize, Serialize};

fn document(root: BTreeMap<String, Value>) -> SourceDocument {
    SourceDocument::new(SourceOrigin::new("test"), root)
}

fn table(entries: &[(&str, Value)]) -> Value {
    Value::Table(
        entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect(),
    )
}

/// Container-default shape: a missing field is filled from the
/// struct's `Default` impl (the interaction the 07.03 derive's
/// generated `Default` participates in; 07.05 owns the mechanism).
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct App {
    host: String,
    port: u16,
    nickname: Option<String>,
    password: String,
}

impl Default for App {
    fn default() -> Self {
        Self {
            host: "localhost".to_owned(),
            port: 5432,
            nickname: None,
            password: "unset".to_owned(),
        }
    }
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Required {
    host: String,
    password: String,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Server {
    token: u16,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Nested {
    server: Server,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictApp {
    name: String,
    password: String,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
enum Mode {
    Auto,
    Fixed(u16),
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct WithMode {
    mode: Mode,
}

#[test]
fn round_trip_through_neutral_tree_covers_required_defaulted_and_option() {
    let document = document(BTreeMap::from([
        ("host".to_owned(), Value::String("db.internal".to_owned())),
        ("password".to_owned(), Value::String("pw-value".to_owned())),
    ]));

    let app: App = from_document(&document).expect("defaulted extraction");
    assert_eq!(
        app,
        App {
            host: "db.internal".to_owned(),
            port: 5432,
            nickname: None,
            password: "pw-value".to_owned(),
        }
    );

    // Serializing back to the neutral tree and extracting again is
    // the round trip the acceptance criteria pin.
    let serialized = to_value(&app).expect("serialize to neutral tree");
    assert_eq!(
        serialized,
        table(&[
            ("host", Value::String("db.internal".to_owned())),
            ("port", Value::Int(5432)),
            ("nickname", Value::Null),
            ("password", Value::String("pw-value".to_owned())),
        ])
    );
    let back: App = from_value(serialized).expect("extract round-tripped value");
    assert_eq!(back, app);
}

#[test]
fn value_round_trip_covers_every_kind() {
    let value = table(&[
        ("null", Value::Null),
        ("bool", Value::Bool(true)),
        ("int", Value::Int(-7)),
        ("float", Value::Float(2.5)),
        ("string", Value::String("text".to_owned())),
        (
            "array",
            Value::Array(vec![Value::Int(1), Value::String("two".to_owned())]),
        ),
        ("nested", table(&[("leaf", Value::Bool(false))])),
    ]);

    assert_eq!(to_value(&value).expect("value to value"), value);
    assert_eq!(
        from_value::<Value>(value.clone()).expect("value from value"),
        value
    );
}

#[test]
fn enum_field_round_trips_through_neutral_tree() {
    for mode in [Mode::Auto, Mode::Fixed(9)] {
        let original = WithMode { mode };
        let value = to_value(&original).expect("serialize enum field");
        assert_eq!(
            from_value::<WithMode>(value).expect("deserialize enum field"),
            original
        );
    }
}

#[test]
fn unknown_fields_are_ignored_by_default_and_document_is_preserved() {
    let document = document(BTreeMap::from([
        ("host".to_owned(), Value::String("db.internal".to_owned())),
        ("password".to_owned(), Value::String("pw-value".to_owned())),
        ("future_flag".to_owned(), Value::Bool(true)),
        (
            "future_table".to_owned(),
            table(&[("nested_unknown", Value::Int(1))]),
        ),
    ]));
    let before = document.clone();

    let app: App = from_document(&document).expect("unknown fields ignored by default");
    assert_eq!(app.host, "db.internal");
    // Store-side half of the split: extraction never drops unknown
    // fields from the document 07.16/07.17 will edit.
    assert_eq!(document, before);
}

#[test]
fn strict_mode_rejects_unknown_field_naming_path_and_expected_shape() {
    let document = document(BTreeMap::from([
        ("name".to_owned(), Value::String("app".to_owned())),
        (
            "password".to_owned(),
            Value::String("sentinel-secret-value".to_owned()),
        ),
        ("bogus".to_owned(), Value::Int(1)),
    ]));
    let before = document.clone();

    let error = from_document::<StrictApp>(&document).expect_err("strict mode rejects unknown");
    let shown = error.to_string();
    assert!(shown.contains("`bogus`"), "error was: {shown}");
    assert!(shown.contains("`name`"), "error was: {shown}");
    assert!(shown.contains("`password`"), "error was: {shown}");
    assert!(
        !shown.contains("sentinel-secret-value"),
        "diagnostic leaked a secret value: {shown}"
    );
    // A failed extraction leaves the preserved document untouched.
    assert_eq!(document, before);
}

#[test]
fn secret_typed_error_names_path_and_expected_without_the_value() {
    let document = document(BTreeMap::from([(
        "server".to_owned(),
        table(&[("token", Value::String("sentinel-secret-value".to_owned()))]),
    )]));

    let error = from_document::<Nested>(&document).expect_err("string token is not a u16");
    let shown = error.to_string();
    assert_eq!(error.path(), Some("server.token"), "error was: {shown}");
    assert!(shown.contains("u16"), "error was: {shown}");
    assert!(
        !shown.contains("sentinel-secret-value"),
        "diagnostic leaked a secret value: {shown}"
    );
}

#[test]
fn missing_required_field_names_the_field_without_value_leak() {
    let document = document(BTreeMap::from([(
        "password".to_owned(),
        Value::String("sentinel-secret-value".to_owned()),
    )]));

    let error = from_document::<Required>(&document).expect_err("host is required");
    let shown = error.to_string();
    assert!(shown.contains("`host`"), "error was: {shown}");
    assert!(
        !shown.contains("sentinel-secret-value"),
        "diagnostic leaked a secret value: {shown}"
    );
}

#[test]
fn enum_unknown_variant_error_never_names_the_document_value() {
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct SecretMode {
        mode: Mode,
    }

    let document = document(BTreeMap::from([(
        "mode".to_owned(),
        Value::String("sentinel-secret-value".to_owned()),
    )]));
    let error = from_document::<SecretMode>(&document).expect_err("unknown variant");
    let shown = error.to_string();
    assert_eq!(error.path(), Some("mode"), "error was: {shown}");
    assert!(
        shown.contains("expected `Auto`, `Fixed`"),
        "error was: {shown}"
    );
    assert!(
        !shown.contains("sentinel-secret-value"),
        "diagnostic leaked a secret value: {shown}"
    );
    assert!(
        !format!("{error:?}").contains("sentinel-secret-value"),
        "debug leaked a secret value: {error:?}"
    );
}

#[test]
fn extraction_error_is_a_std_error_without_a_value_source() {
    fn assert_error<T: std::error::Error>() {}
    assert_error::<DeserializeError>();
    let error = from_value::<Required>(table(&[])).expect_err("empty document");
    assert!(std::error::Error::source(&error).is_none());
}
