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
fn every_neutral_kind_round_trips_through_a_typed_struct() {
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct AllKinds {
        absent: Option<String>,
        flag: bool,
        count: i64,
        ratio: f64,
        name: String,
        tags: Vec<String>,
        nested: Required,
    }

    let neutral = table(&[
        ("absent", Value::Null),
        ("flag", Value::Bool(true)),
        ("count", Value::Int(-7)),
        ("ratio", Value::Float(2.5)),
        ("name", Value::String("text".to_owned())),
        ("tags", Value::Array(vec![Value::String("a".to_owned())])),
        (
            "nested",
            table(&[
                ("host", Value::String("db.internal".to_owned())),
                ("password", Value::String("pw".to_owned())),
            ]),
        ),
    ]);
    let expected = AllKinds {
        absent: None,
        flag: true,
        count: -7,
        ratio: 2.5,
        name: "text".to_owned(),
        tags: vec!["a".to_owned()],
        nested: Required {
            host: "db.internal".to_owned(),
            password: "pw".to_owned(),
        },
    };

    assert_eq!(
        from_value::<AllKinds>(neutral.clone()).expect("extract every kind"),
        expected
    );
    assert_eq!(to_value(&expected).expect("serialize every kind"), neutral);
}

#[test]
fn dotted_keys_serialize_literally_in_both_directions() {
    // Neutral contract (source.rs): a quoted dotted key stays one
    // segment. The engine serializer would split it into a path.
    let map = BTreeMap::from([("a.b".to_owned(), 1_i64)]);
    assert_eq!(
        to_value(&map).expect("dotted map key"),
        table(&[("a.b", Value::Int(1))])
    );

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Renamed {
        #[serde(rename = "a.b")]
        ab: i64,
    }

    let renamed = Renamed { ab: 1 };
    let neutral = to_value(&renamed).expect("renamed field");
    assert_eq!(neutral, table(&[("a.b", Value::Int(1))]));
    assert_eq!(
        from_value::<Renamed>(neutral).expect("renamed round-trip"),
        renamed
    );
}

#[test]
fn empty_containers_serialize_and_round_trip() {
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Inner {
        values: Vec<i64>,
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Containers {
        tags: Vec<String>,
        labels: BTreeMap<String, String>,
        inner: Inner,
        enabled: bool,
    }

    for original in [
        Containers {
            tags: vec![],
            labels: BTreeMap::new(),
            inner: Inner { values: vec![] },
            enabled: true,
        },
        Containers {
            tags: vec!["a".to_owned()],
            labels: BTreeMap::from([("k".to_owned(), "v".to_owned())]),
            inner: Inner { values: vec![1] },
            enabled: false,
        },
    ] {
        let neutral = to_value(&original).expect("serialize containers");
        assert_eq!(
            from_value::<Containers>(neutral).expect("containers round-trip"),
            original
        );
    }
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
    // Duty 3/7 rebuilt diagnostics name the retrieval root and the
    // expected type; engine error text (which would quote values)
    // is discarded entirely.
    assert!(shown.contains("StrictApp"), "error was: {shown}");
    assert!(
        !shown.contains("sentinel-secret-value"),
        "diagnostic leaked a secret value: {shown}"
    );
    assert!(
        !format!("{error:?}").contains("sentinel-secret-value"),
        "debug leaked a secret value: {error:?}"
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
    assert!(shown.contains("Nested"), "error was: {shown}");
    assert!(
        !format!("{error:?}").contains("sentinel-secret-value"),
        "debug leaked a secret value: {error:?}"
    );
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
    assert!(shown.contains("Required"), "error was: {shown}");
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
    assert!(shown.contains("SecretMode"), "error was: {shown}");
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
fn engine_numeric_string_coercion_is_pinned_deliberately() {
    // ADR-33 assigns deserialize correctness to the engine; its
    // numeric-string coercion is therefore accepted behavior for
    // typed extraction (environment string coercion proper is the
    // separate 07.09 layer). Pinned so an engine upgrade cannot
    // change it silently.
    assert_eq!(
        from_value::<u16>(Value::String("1234".to_owned())).expect("engine coerces"),
        1234
    );
    assert!(
        from_value::<u16>(Value::String("not-a-number".to_owned())).is_err(),
        "non-numeric strings still fail"
    );
}

#[test]
fn extraction_error_is_a_std_error_without_a_value_source() {
    fn assert_error<T: std::error::Error>() {}
    assert_error::<DeserializeError>();
    let error = from_value::<Required>(table(&[])).expect_err("empty document");
    assert!(std::error::Error::source(&error).is_none());
}
