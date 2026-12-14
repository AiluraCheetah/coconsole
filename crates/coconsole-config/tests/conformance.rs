//! 07.04 conformance tests: the shipped TOML adapter and a fake
//! external adapter are driven through the same public contract
//! checks (`tests/common/mod.rs`) an external author runs against
//! their own adapter — origin reporting, layered document shape,
//! error redaction, and extension handling (none, supported,
//! unsupported).

mod common;

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use coconsole_config::{
    ConfigError, ConfigSource, SourceDocument, SourceOrigin, TomlFileSource, Value,
};
use common::{
    TestDir, assert_error_redacts_secrets, assert_extension_gate, assert_origin_reporting,
};

const SECRET: &str = "s3cr3t-sentinel-value";

/// A minimal adapter written from outside the crate, against the
/// public contract only: no file-format types appear here. It proves
/// the extension surface a downstream author actually gets.
struct InMemorySource {
    origin: SourceOrigin,
    root: BTreeMap<String, Value>,
    fail: bool,
}

impl ConfigSource for InMemorySource {
    fn origin(&self) -> SourceOrigin {
        self.origin.clone()
    }

    fn load(&self) -> Result<SourceDocument, ConfigError> {
        if self.fail {
            return Err(ConfigError::InvalidDocument {
                origin: self.origin.clone(),
                reason: "in-memory document is invalid",
            });
        }
        Ok(SourceDocument::new(self.origin.clone(), self.root.clone()))
    }
}

fn document_with_secret() -> BTreeMap<String, Value> {
    BTreeMap::from([("token".to_owned(), Value::String(SECRET.to_owned()))])
}

#[test]
fn toml_source_should_report_origin_and_load_over_real_file() {
    let dir = TestDir::new("origin-reporting");
    let path = dir.write("config.toml", "title = \"demo\"\n");
    let source = TomlFileSource::with_label("project", &path);

    assert_eq!(source.path(), path.as_path());
    assert_eq!(
        source.origin(),
        SourceOrigin::with_path("project", &path),
        "origin names the layer and the file"
    );
    assert_origin_reporting(&source);
}

#[test]
fn toml_source_should_load_layered_document_shape_as_written() {
    let dir = TestDir::new("layered-shape");
    let path = dir.write(
        "config.toml",
        concat!(
            "title = \"demo\"\n",
            "count = 3\n",
            "ratio = 1.5\n",
            "enabled = true\n",
            "tags = [\"a\", \"b\"]\n",
            "when = 2026-12-13T10:30:00Z\n",
            "\"quoted.key\" = \"kept-as-one-segment\"\n",
            "[server]\n",
            "host = \"localhost\"\n",
            "port = 8080\n",
            "[server.tls]\n",
            "enabled = false\n",
        ),
    );
    let source = TomlFileSource::new(&path);

    let document = source.load().expect("real TOML file loads");
    let expected = BTreeMap::from([
        ("count".to_owned(), Value::Int(3)),
        ("enabled".to_owned(), Value::Bool(true)),
        (
            "quoted.key".to_owned(),
            Value::String("kept-as-one-segment".to_owned()),
        ),
        ("ratio".to_owned(), Value::Float(1.5)),
        (
            "server".to_owned(),
            Value::Table(BTreeMap::from([
                ("host".to_owned(), Value::String("localhost".to_owned())),
                ("port".to_owned(), Value::Int(8080)),
                (
                    "tls".to_owned(),
                    Value::Table(BTreeMap::from([("enabled".to_owned(), Value::Bool(false))])),
                ),
            ])),
        ),
        (
            "tags".to_owned(),
            Value::Array(vec![
                Value::String("a".to_owned()),
                Value::String("b".to_owned()),
            ]),
        ),
        ("title".to_owned(), Value::String("demo".to_owned())),
        // ADR-33 duty 6: TOML datetimes have no neutral kind and
        // extract as their TOML textual form.
        (
            "when".to_owned(),
            Value::String("2026-12-13T10:30:00Z".to_owned()),
        ),
    ]);
    assert_eq!(document.root(), &expected);
}

#[test]
fn toml_source_should_load_empty_file_as_empty_document() {
    let dir = TestDir::new("empty-file");
    let path = dir.write("config.toml", "");
    let source = TomlFileSource::new(&path);

    let document = source.load().expect("empty TOML file loads");
    assert!(document.root().is_empty());
}

#[test]
fn toml_source_should_decide_extensionless_path_by_parser_alone() {
    let dir = TestDir::new("extensionless");
    let path = dir.write("config", "title = \"demo\"\n");
    let source = TomlFileSource::new(&path);

    let document = source.load().expect("extensionless valid TOML loads");
    assert_eq!(
        document.root().get("title"),
        Some(&Value::String("demo".to_owned()))
    );
}

#[test]
fn toml_source_should_accept_uppercase_extension() {
    let dir = TestDir::new("uppercase-extension");
    let path = dir.write("CONFIG.TOML", "title = \"demo\"\n");
    let source = TomlFileSource::new(&path);

    assert!(source.load().is_ok(), "extension gate is case-insensitive");
}

#[test]
fn toml_source_should_reject_unsupported_extension_before_parsing() {
    let dir = TestDir::new("unsupported-extension");
    let valid = dir.write("config.env", "title = \"demo\"\n");
    let invalid = dir.write("broken.env", "this is not = valid toml [\n");
    let source = TomlFileSource::new(&valid);

    let expected = ConfigError::UnsupportedExtension {
        origin: source.origin(),
        extension: "env".to_owned(),
        supported: vec!["toml".to_owned()],
    };
    assert_eq!(
        source
            .load()
            .expect_err("valid TOML under .env is still rejected"),
        expected
    );

    let broken_source = TomlFileSource::new(&invalid);
    assert_eq!(
        broken_source
            .load()
            .expect_err("invalid TOML under .env fails at the gate, not the parser"),
        ConfigError::UnsupportedExtension {
            origin: broken_source.origin(),
            extension: "env".to_owned(),
            supported: vec!["toml".to_owned()],
        }
    );
}

#[test]
fn toml_source_should_pass_extension_gate_checks() {
    let dir = TestDir::new("extension-gate");
    let supported = dir.write("config.toml", "title = \"demo\"\n");
    let unsupported = dir.write("config.env", "title = \"demo\"\n");
    let extensionless = dir.write("config", "title = \"demo\"\n");
    let source = TomlFileSource::new(&supported);

    assert_extension_gate(&source, &supported, &unsupported, &extensionless);
}

#[test]
fn toml_source_should_redact_secret_from_parse_error() {
    let dir = TestDir::new("parse-redaction");
    // The secret sits on the offending line itself: a forwarded
    // upstream diagnostic would quote it verbatim.
    let path = dir.write("config.toml", &format!("token = \"{SECRET}\n"));
    let source = TomlFileSource::with_label("project", &path);

    let error = source.load().expect_err("unterminated string fails");
    assert!(
        matches!(error, ConfigError::Parse { line: Some(1), .. }),
        "parse error keeps only the position, got {error:?}"
    );
    assert_error_redacts_secrets(&error, &[SECRET]);
}

#[test]
fn toml_source_should_report_missing_file_by_kind_only() {
    let dir = TestDir::new("missing-file");
    let path: PathBuf = dir.path().join("absent.toml");
    let source = TomlFileSource::new(&path);

    let error = source.load().expect_err("missing file fails to load");
    assert_eq!(
        error,
        ConfigError::Io {
            origin: source.origin(),
            kind: ErrorKind::NotFound,
        }
    );
    assert_error_redacts_secrets(&error, &[SECRET]);
}

#[test]
fn external_source_should_pass_the_same_conformance_checks() {
    let passing = InMemorySource {
        origin: SourceOrigin::new("environment"),
        root: document_with_secret(),
        fail: false,
    };
    assert_origin_reporting(&passing);
    let document = passing.load().expect("in-memory source loads");
    assert_eq!(document.root(), &document_with_secret());

    let failing = InMemorySource {
        origin: SourceOrigin::new("environment"),
        root: document_with_secret(),
        fail: true,
    };
    let error = failing.load().expect_err("failing source reports an error");
    assert_error_redacts_secrets(&error, &[SECRET]);

    // A source that declares no extensions rejects every extension
    // at the gate; only extensionless paths reach its load.
    let gate_path = Path::new("anywhere.toml");
    assert!(matches!(
        failing.check_extension(gate_path),
        Err(ConfigError::UnsupportedExtension { .. })
    ));
}
