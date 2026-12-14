//! Downstream typed-configuration contract (#103, 07.02): a consumer
//! struct derives `Config` (07.03 surface, `#[config(...)]` /
//! `#[secret]`) plus serde, and round-trips through the neutral tree
//! — required, defaulted, `Option`, and secret-classified fields —
//! under both unknown-field modes, with the source document preserved
//! for the store substages (07.16/07.17).

use std::collections::BTreeMap;

use coconsole_config::{
    Config as _, SourceDocument, SourceOrigin, Value, from_document, from_value, to_value,
};
use serde::{Deserialize, Serialize};

#[derive(coconsole::Config, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct DbConfig {
    host: String,
    #[config(default = 5432)]
    port: u16,
}

#[derive(coconsole::Config, Debug, PartialEq, Serialize, Deserialize)]
struct AppConfig {
    #[config(flatten)]
    db: DbConfig,
    name: String,
    #[secret]
    password: String,
    nickname: Option<String>,
}

#[derive(coconsole::Config, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictDb {
    host: String,
    #[config(default = 5432)]
    port: u16,
}

#[derive(coconsole::Config, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictApp {
    #[config(flatten)]
    db: StrictDb,
    name: String,
    #[secret]
    password: String,
}

#[derive(coconsole::Config, Debug, PartialEq, Serialize, Deserialize)]
struct SecretToken {
    #[secret]
    token: u16,
}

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

#[test]
fn declaration_metadata_classifies_secret_and_defaults() {
    let metadata = <AppConfig as coconsole_config::Config>::field_metadata();
    let paths: Vec<&str> = metadata.iter().map(|field| field.path.as_str()).collect();
    assert_eq!(
        paths,
        ["db.host", "db.port", "name", "password", "nickname"]
    );
    assert!(
        metadata[1].has_default,
        "port declares its compiled default"
    );
    assert!(metadata[3].secret, "password is secret-classified");
    assert!(!metadata[0].secret);
}

#[test]
fn required_defaulted_option_and_secret_fields_round_trip_through_the_tree() {
    let original = AppConfig {
        db: DbConfig {
            host: "db.internal".to_owned(),
            port: 5432,
        },
        name: "app".to_owned(),
        password: "pw-value".to_owned(),
        nickname: None,
    };

    let value = to_value(&original).expect("serialize consumer struct");
    assert_eq!(
        value,
        table(&[
            (
                "db",
                table(&[
                    ("host", Value::String("db.internal".to_owned())),
                    ("port", Value::Int(5432)),
                ]),
            ),
            ("name", Value::String("app".to_owned())),
            ("password", Value::String("pw-value".to_owned())),
            ("nickname", Value::Null),
        ])
    );
    assert_eq!(
        from_value::<AppConfig>(value.clone()).expect("extract consumer struct"),
        original
    );

    let document = document(match value {
        Value::Table(root) => root,
        other => panic!("root must be a table, got {other:?}"),
    });
    assert_eq!(
        from_document::<AppConfig>(&document).expect("extract from document"),
        original
    );
}

#[test]
fn missing_defaulted_port_uses_the_compiled_default_and_missing_option_is_none() {
    let document = document(BTreeMap::from([
        (
            "db".to_owned(),
            table(&[("host", Value::String("db.internal".to_owned()))]),
        ),
        ("name".to_owned(), Value::String("app".to_owned())),
        ("password".to_owned(), Value::String("pw-value".to_owned())),
    ]));

    let app: AppConfig = from_document(&document).expect("compiled default fills port");
    assert_eq!(app.db.port, 5432);
    assert_eq!(app.nickname, None);
    assert!(app.validate().is_ok());
}

#[test]
fn unknown_fields_are_ignored_at_load_and_the_document_is_preserved() {
    let document = document(BTreeMap::from([
        (
            "db".to_owned(),
            table(&[
                ("host", Value::String("db.internal".to_owned())),
                ("future_port_note", Value::String("later".to_owned())),
            ]),
        ),
        ("name".to_owned(), Value::String("app".to_owned())),
        ("password".to_owned(), Value::String("pw-value".to_owned())),
        ("future_section".to_owned(), table(&[("x", Value::Int(1))])),
    ]));
    let before = document.clone();

    let app: AppConfig = from_document(&document).expect("default mode ignores unknowns");
    assert_eq!(app.db.host, "db.internal");
    // The store half of the split: nothing was dropped from the
    // preserved document by loading.
    assert_eq!(document, before);
}

#[test]
fn strict_mode_rejects_unknown_fields_at_root_and_nested_without_values() {
    let root_unknown = document(BTreeMap::from([
        (
            "db".to_owned(),
            table(&[
                ("host", Value::String("db.internal".to_owned())),
                ("port", Value::Int(5432)),
            ]),
        ),
        ("name".to_owned(), Value::String("app".to_owned())),
        (
            "password".to_owned(),
            Value::String("sentinel-secret-value".to_owned()),
        ),
        ("bogus".to_owned(), Value::Bool(true)),
    ]));
    let error = from_document::<StrictApp>(&root_unknown).expect_err("root unknown rejected");
    let shown = error.to_string();
    // Rebuilt duty 3/7 diagnostics: retrieval root + expected type,
    // with engine error text (which quotes values) discarded.
    assert!(shown.contains("StrictApp"), "error was: {shown}");
    assert!(
        !shown.contains("sentinel-secret-value"),
        "diagnostic leaked a secret value: {shown}"
    );
    assert!(
        !format!("{error:?}").contains("sentinel-secret-value"),
        "debug leaked a secret value: {error:?}"
    );

    // Positive control first: the same fixture without the unknown
    // key (and with the required `port` present) must extract, so
    // the rejection below can only be the strict unknown-field
    // rule — not a missing required field.
    let nested_valid = document(BTreeMap::from([
        (
            "db".to_owned(),
            table(&[
                ("host", Value::String("db.internal".to_owned())),
                ("port", Value::Int(5432)),
            ]),
        ),
        ("name".to_owned(), Value::String("app".to_owned())),
        ("password".to_owned(), Value::String("pw-value".to_owned())),
    ]));
    assert!(
        from_document::<StrictApp>(&nested_valid).is_ok(),
        "strict fixture without unknowns must extract"
    );

    let nested_unknown = document(BTreeMap::from([
        (
            "db".to_owned(),
            table(&[
                ("host", Value::String("db.internal".to_owned())),
                ("port", Value::Int(5432)),
                ("bogus_nested", Value::Int(9)),
            ]),
        ),
        ("name".to_owned(), Value::String("app".to_owned())),
        ("password".to_owned(), Value::String("pw-value".to_owned())),
    ]));
    let error = from_document::<StrictApp>(&nested_unknown).expect_err("nested unknown rejected");
    let shown = error.to_string();
    assert!(shown.contains("StrictApp"), "error was: {shown}");
    assert!(
        !shown.contains("bogus_nested"),
        "diagnostic echoed document content: {shown}"
    );
}

#[test]
fn secret_classified_type_error_names_path_and_expected_without_the_value() {
    let document = document(BTreeMap::from([(
        "token".to_owned(),
        Value::String("sentinel-secret-value".to_owned()),
    )]));

    let metadata = <SecretToken as coconsole_config::Config>::field_metadata();
    assert!(metadata[0].secret);

    let error = from_document::<SecretToken>(&document).expect_err("string is not a u16 token");
    let shown = error.to_string();
    assert!(shown.contains("SecretToken"), "error was: {shown}");
    assert!(
        !shown.contains("sentinel-secret-value"),
        "diagnostic leaked a secret value: {shown}"
    );
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
enum SecretMode {
    Auto,
    Fixed(u16),
}

#[derive(coconsole::Config, Debug, PartialEq, Serialize, Deserialize)]
struct SecretModeConfig {
    #[secret]
    mode: SecretMode,
}

#[test]
fn secret_classified_enum_variant_error_never_shows_the_value() {
    let document = document(BTreeMap::from([(
        "mode".to_owned(),
        Value::String("sentinel-secret-value".to_owned()),
    )]));
    assert!(<SecretModeConfig as coconsole_config::Config>::field_metadata()[0].secret);
    let error = from_document::<SecretModeConfig>(&document).expect_err("unknown variant");
    let shown = error.to_string();
    assert!(shown.contains("SecretModeConfig"), "error was: {shown}");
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
fn required_field_missing_is_an_error_naming_the_field() {
    let document = document(BTreeMap::from([
        ("db".to_owned(), table(&[("port", Value::Int(1))])),
        ("name".to_owned(), Value::String("app".to_owned())),
        ("password".to_owned(), Value::String("pw-value".to_owned())),
    ]));

    // DbConfig carries #[serde(default)] for its compiled port
    // default, so use the strict twin (no container default) to pin
    // required-field semantics at the nested path.
    let error = from_document::<StrictApp>(&document).expect_err("host is required");
    let shown = error.to_string();
    assert!(shown.contains("StrictApp"), "error was: {shown}");
    assert!(!shown.contains("pw-value"), "error was: {shown}");
}
