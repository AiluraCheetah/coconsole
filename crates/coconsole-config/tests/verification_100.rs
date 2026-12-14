//! Independent regression probes for issue #100 (07.04): the neutral
//! source adapter contract, the default TOML adapter, the pre-parse
//! extension gate, and error redaction.
//!
//! Public API only (an integration test is a separate crate): no `toml`
//! type is named here.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use coconsole_config::{
    ConfigError, ConfigSource, SourceDocument, SourceOrigin, TomlFileSource, Value,
};
use common::TestDir;

const SECRET: &str = "s3cr3t-sentinel-value";

fn assert_no_secret(error: &ConfigError) {
    let display = error.to_string();
    let debug = format!("{error:?}");
    assert!(
        !display.contains(SECRET),
        "display leaked the secret: {display}"
    );
    assert!(!debug.contains(SECRET), "debug leaked the secret: {debug}");
    assert!(
        std::error::Error::source(error).is_none(),
        "upstream error attached"
    );
}

/// S1: error redaction holds for every realistic TOML failure.
#[test]
fn config_errors_should_never_carry_secret_values() {
    let dir = TestDir::new("verification-redaction");
    let cases = [
        ("unterminated.toml", format!("token = \"{SECRET}\n")),
        ("bare.toml", format!("token = {SECRET}\n")),
        (
            "duplicate.toml",
            format!("token = \"{SECRET}\"\ntoken = \"other\"\n"),
        ),
        (
            "table-conflict.toml",
            format!("[a]\nb = \"{SECRET}\"\n[a.b]\n"),
        ),
        (
            "bad-datetime.toml",
            format!("when = 2026-13-45 # {SECRET}\n"),
        ),
    ];
    for (name, contents) in cases {
        let path = dir.write(name, &contents);
        let source = TomlFileSource::with_label("project", &path);
        let error = source.load().expect_err("the document should fail");
        assert!(
            matches!(&error, ConfigError::Parse { .. }),
            "{name}: {error:?}"
        );
        assert_no_secret(&error);
        assert_eq!(error.origin(), &source.origin());
    }
}

/// S1: invalid UTF-8 is an I/O kind only, never file content.
#[test]
fn invalid_utf8_should_be_io_invalid_data_without_secret() {
    let dir = TestDir::new("verification-utf8");
    let mut bytes = format!("token = \"{SECRET}\"\n").into_bytes();
    bytes.extend_from_slice(&[0xff, 0xfe, b'\n']);
    let path = dir.path().join("config.toml");
    fs::write(&path, &bytes).expect("write invalid UTF-8 file");
    let source = TomlFileSource::new(&path);
    let error = source.load().expect_err("invalid UTF-8 fails");
    assert_eq!(
        error,
        ConfigError::Io {
            origin: source.origin(),
            kind: ErrorKind::InvalidData,
        }
    );
    assert_no_secret(&error);
}

/// S3: the extension gate rejects before parsing and leaves
/// extensionless paths to the parser.
#[test]
fn extension_gate_should_run_before_parsing() {
    let dir = TestDir::new("verification-gate");
    let valid_env = dir.write("valid.env", "title = \"demo\"\n");
    let invalid_env = dir.write("invalid.env", "this is not = valid toml [\n");
    let extensionless_valid = dir.write("config", "title = \"demo\"\n");
    let extensionless_invalid = dir.write("broken", "this is not = valid toml [\n");

    let source = TomlFileSource::new(&valid_env);
    let error = source
        .load()
        .expect_err("valid TOML under .env is still rejected");
    assert_eq!(
        error,
        ConfigError::UnsupportedExtension {
            origin: source.origin(),
            extension: "env".to_owned(),
            supported: vec!["toml".to_owned()],
        }
    );

    let error = TomlFileSource::new(&invalid_env)
        .load()
        .expect_err("invalid TOML under .env");
    assert!(
        matches!(&error, ConfigError::UnsupportedExtension { .. }),
        "the gate must precede parsing: {error:?}"
    );

    assert!(TomlFileSource::new(&extensionless_valid).load().is_ok());
    let error = TomlFileSource::new(&extensionless_invalid)
        .load()
        .expect_err("extensionless invalid TOML");
    assert!(matches!(&error, ConfigError::Parse { .. }), "{error:?}");

    let uppercase = dir.write("CONFIG.TOML", "title = \"demo\"\n");
    assert!(TomlFileSource::new(&uppercase).load().is_ok());
}

/// S2: TOML maps as written to the neutral tree.
#[test]
fn toml_document_should_map_as_written_to_the_neutral_tree() {
    let dir = TestDir::new("verification-shape");
    let path = dir.write(
        "config.toml",
        concat!(
            "\"quoted.key\" = \"one-segment\"\n",
            "a.b = 7\n",
            "when = 1979-05-27T07:32:00Z\n",
            "tags = [\"a\", \"b\"]\n",
            "[server.tls]\n",
            "enabled = false\n",
            "[[products]]\n",
            "name = \"hammer\"\n",
        ),
    );
    let document = TomlFileSource::new(&path).load().expect("valid TOML loads");
    let root = document.root();
    assert_eq!(
        root.get("quoted.key"),
        Some(&Value::String("one-segment".to_owned()))
    );
    assert_eq!(
        root.get("a"),
        Some(&Value::Table(BTreeMap::from([(
            "b".to_owned(),
            Value::Int(7)
        )])))
    );
    assert_eq!(
        root.get("when"),
        Some(&Value::String("1979-05-27T07:32:00Z".to_owned()))
    );
    assert_eq!(
        root.get("tags"),
        Some(&Value::Array(vec![
            Value::String("a".to_owned()),
            Value::String("b".to_owned()),
        ]))
    );
    assert_eq!(
        root.get("server"),
        Some(&Value::Table(BTreeMap::from([(
            "tls".to_owned(),
            Value::Table(BTreeMap::from([("enabled".to_owned(), Value::Bool(false))])),
        )])))
    );
    assert_eq!(
        root.get("products"),
        Some(&Value::Array(vec![Value::Table(BTreeMap::from([(
            "name".to_owned(),
            Value::String("hammer".to_owned()),
        )]))]))
    );

    let empty = dir.write("empty.toml", "");
    assert!(
        TomlFileSource::new(&empty)
            .load()
            .expect("empty loads")
            .root()
            .is_empty()
    );

    let duplicate = dir.write("duplicate.toml", "token = 1\ntoken = 2\n");
    assert!(matches!(
        TomlFileSource::new(&duplicate).load(),
        Err(ConfigError::Parse { .. })
    ));
}

struct Snapshot {
    origin: SourceOrigin,
    root: BTreeMap<String, Value>,
}

impl ConfigSource for Snapshot {
    fn origin(&self) -> SourceOrigin {
        self.origin.clone()
    }

    fn load(&self) -> Result<SourceDocument, ConfigError> {
        Ok(SourceDocument::new(self.origin.clone(), self.root.clone()))
    }
}

/// S5/S8: the contract is implementable from the public API alone, with
/// no file-format types in scope.
#[test]
fn downstream_style_adapter_should_implement_the_contract() {
    let snapshot = Snapshot {
        origin: SourceOrigin::new("environment"),
        root: BTreeMap::from([("k".to_owned(), Value::Int(1))]),
    };
    let document: SourceDocument = snapshot.load().expect("snapshot loads");
    assert_eq!(document.origin(), &SourceOrigin::new("environment"));
    assert_eq!(document.root().get("k"), Some(&Value::Int(1)));
    assert!(snapshot.check_extension(Path::new("any.toml")).is_err());
    assert!(snapshot.check_extension(Path::new("any")).is_ok());
}
