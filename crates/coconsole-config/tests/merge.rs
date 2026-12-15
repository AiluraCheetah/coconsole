//! SPEC-19 merge verification for issue #104 (07.11): the selected
//! `config` 0.15.27 engine behind this crate's stamped-source wrapper,
//! exercised over real files through the 07.04 neutral contract.
//!
//! The five-layer fixture mirrors experiment 07-01 phase 2. Divergence
//! pins (engine behaviors a wrapper must own or record) say so in their
//! names/comments: dotted-key canonicalization by the merge setter,
//! written-case preservation with case-sensitive lookup, datetime as
//! string on both paths, and the equal-value snapshot-diff correction.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use coconsole_config::{
    ConfigSource, LayerStack, MergeError, SourceDocument, SourceOrigin, TomlFileSource, Value,
    merge_layers,
};
use common::TestDir;

const LAYERS: [&str; 5] = ["defaults", "user", "project", "environment", "overrides"];
const SECRET: &str = "sentinel-secret-port";

/// The five-layer real-file fixture. Returned paths are in `LAYERS` order.
fn standard_files(dir: &TestDir) -> Vec<PathBuf> {
    dir.write(
        "defaults.toml",
        "tags=['default']\n\
         [server]\nhost='127.0.0.1'\nport=8000\nworkers=1\ntoken='fixture'\n\
         [limits]\nrate=10\nburst=20\n\
         [[items]]\nname='base'\nweight=1\n",
    );
    dir.write(
        "user.toml",
        "tags=['user','discarded']\n[server]\nhost='user.example'\nworkers=2\n",
    );
    dir.write(
        "project.toml",
        "tags=['project']\n[server]\nport=8100\nworkers=4\n\
         [limits]\nburst=99\n\
         [[items]]\nname='project'\nweight=3\n",
    );
    dir.write(
        "environment.toml",
        "[server]\nhost='env.example'\ntoken='env-secret'\n",
    );
    dir.write("overrides.toml", "[server]\nport=9000\n");
    LAYERS
        .iter()
        .map(|layer| dir.path().join(format!("{layer}.toml")))
        .collect()
}

fn load_layers(paths: &[PathBuf]) -> Vec<SourceDocument> {
    paths
        .iter()
        .zip(LAYERS)
        .map(|(path, layer)| {
            TomlFileSource::with_label(layer, path)
                .load()
                .expect("fixture file loads")
        })
        .collect()
}

fn origin_at(paths: &[PathBuf], layer: usize) -> SourceOrigin {
    SourceOrigin::with_path(LAYERS[layer], &paths[layer])
}

/// Navigates the merged neutral tree by dotted path, independently of
/// the crate's own lookup helpers.
fn leaf<'a>(root: &'a BTreeMap<String, Value>, path: &str) -> &'a Value {
    let mut current = root
        .get(path.split('.').next().expect("non-empty path"))
        .expect("top-level key exists");
    for segment in path.split('.').skip(1) {
        current = current
            .as_table()
            .expect("intermediate value is a table")
            .get(segment)
            .expect("nested key exists");
    }
    current
}

#[test]
fn merged_precedence_recursive_tables_and_array_replacement_should_hold() {
    let dir = TestDir::new("verification-precedence");
    let paths = standard_files(&dir);
    let documents = load_layers(&paths);
    let documents_before = documents.clone();

    let merged = merge_layers(&documents).expect("layers merge");
    assert_eq!(documents, documents_before, "merge must not mutate inputs");

    let root = merged.root();
    // Highest layer wins each leaf; lower leaves survive recursive merges.
    assert_eq!(leaf(root, "server.host").as_str(), Some("env.example"));
    assert_eq!(leaf(root, "server.port").as_i64(), Some(9000));
    assert_eq!(leaf(root, "server.workers").as_i64(), Some(4));
    assert_eq!(leaf(root, "server.token").as_str(), Some("env-secret"));
    assert_eq!(leaf(root, "limits.rate").as_i64(), Some(10));
    assert_eq!(leaf(root, "limits.burst").as_i64(), Some(99));
    // Arrays replace, never concatenate — including arrays of tables.
    assert_eq!(
        leaf(root, "tags"),
        &Value::Array(vec![Value::String("project".to_owned())])
    );
    let items = leaf(root, "items").as_array().expect("items is an array");
    assert_eq!(items.len(), 1);
    assert_eq!(leaf(items_table(items), "name").as_str(), Some("project"));
    assert_eq!(leaf(items_table(items), "weight").as_i64(), Some(3));
    // The crate's own dotted lookup agrees (and misses cleanly).
    assert_eq!(merged.value_at("server.port"), Some(&Value::Int(9000)));
    assert_eq!(merged.value_at("server.nope"), None);
    assert_eq!(merged.value_at("server.port.deeper"), None);
}

fn items_table(items: &[Value]) -> &BTreeMap<String, Value> {
    items[0].as_table().expect("array-of-tables element")
}

#[test]
fn stamped_leaf_origins_should_name_the_winning_layer_and_skip_tables() {
    let dir = TestDir::new("verification-origins");
    let paths = standard_files(&dir);
    let merged = merge_layers(&load_layers(&paths)).expect("layers merge");

    let origins = merged.leaf_origins();
    assert_eq!(
        origins.get("server.host"),
        Some(&origin_at(&paths, 3)),
        "environment wins host"
    );
    assert_eq!(
        origins.get("server.port"),
        Some(&origin_at(&paths, 4)),
        "overrides wins port"
    );
    assert_eq!(
        origins.get("server.workers"),
        Some(&origin_at(&paths, 2)),
        "project wins workers"
    );
    assert_eq!(
        origins.get("limits.rate"),
        Some(&origin_at(&paths, 0)),
        "defaults keep rate"
    );
    assert_eq!(
        origins.get("tags"),
        Some(&origin_at(&paths, 2)),
        "project wins the replaced array"
    );
    assert_eq!(
        origins.get("items"),
        Some(&origin_at(&paths, 2)),
        "project wins the replaced array of tables"
    );
    // ADR-33 duty 2: table nodes carry no single origin after a merge.
    assert!(
        !origins.contains_key("server"),
        "table path must not claim one layer: {origins:?}"
    );
    assert!(
        !origins.contains_key("items.name"),
        "array elements are not leaves of their own"
    );
}

#[test]
fn layer_diffs_should_attribute_each_cumulative_change() {
    let dir = TestDir::new("verification-diffs");
    let paths = standard_files(&dir);
    let merged = merge_layers(&load_layers(&paths)).expect("layers merge");

    let diffs = merged.layer_diffs();
    assert_eq!(diffs.len(), LAYERS.len());
    for (diff, layer) in diffs.iter().zip(&LAYERS) {
        assert_eq!(diff.origin().label(), *layer);
    }
    // Defaults introduce their leaves wholesale.
    let defaults = &diffs[0];
    assert_eq!(defaults.set().get("server.port"), Some(&Value::Int(8000)));
    assert_eq!(defaults.set().get("limits.rate"), Some(&Value::Int(10)));
    assert!(defaults.removed().is_empty());
    // User replaces tags and host/workers but introduces nothing else.
    let user = &diffs[1];
    assert_eq!(
        user.set().get("tags"),
        Some(&Value::Array(vec![
            Value::String("user".to_owned()),
            Value::String("discarded".to_owned()),
        ]))
    );
    assert_eq!(user.set().get("server.port"), None);
    // Project deep-merges limits: burst changes, rate is untouched.
    let project = &diffs[2];
    assert_eq!(project.set().get("limits.burst"), Some(&Value::Int(99)));
    assert_eq!(project.set().get("limits.rate"), None);
    // Overrides change only the port.
    let overrides = &diffs[4];
    assert_eq!(overrides.set().len(), 1);
    assert_eq!(overrides.set().get("server.port"), Some(&Value::Int(9000)));
    assert!(overrides.removed().is_empty());
}

#[test]
fn equal_value_override_should_be_corrected_to_the_winning_layer() {
    // Bounded-corrector pin: a pure value diff is blind when a higher
    // layer repeats the winning value (07.01 finding 10). The stamped
    // attribution corrects the diff to the overriding layer.
    let dir = TestDir::new("verification-equal-value");
    let paths = standard_files(&dir);
    dir.write("overrides.toml", "[server]\nport=8100\n");
    let merged = merge_layers(&load_layers(&paths)).expect("layers merge");

    assert_eq!(
        merged.leaf_origins().get("server.port"),
        Some(&origin_at(&paths, 4)),
        "the repeating override still wins provenance"
    );
    let overrides = &merged.layer_diffs()[4];
    assert_eq!(
        overrides.set().get("server.port"),
        Some(&Value::Int(8100)),
        "the diff records the layer that restamped the leaf"
    );
}

#[test]
fn equal_value_restamp_with_identical_origins_should_record_the_diff() {
    // Review pin: two layers may share one SourceOrigin. Restamp
    // detection must compare winning layer positions, not restored
    // origin values, or the higher layer's equal-value repeat
    // vanishes from its diff.
    let below = SourceDocument::new(
        SourceOrigin::new("same"),
        BTreeMap::from([("x".to_owned(), Value::Int(1))]),
    );
    let above = SourceDocument::new(
        SourceOrigin::new("same"),
        BTreeMap::from([("x".to_owned(), Value::Int(1))]),
    );
    let merged = merge_layers(&[below, above]).expect("layers merge");
    assert_eq!(
        merged.leaf_origins().get("x").map(|o| o.label()),
        Some("same")
    );
    assert_eq!(
        merged.layer_diffs()[1].set().get("x"),
        Some(&Value::Int(1)),
        "the repeating layer must be recorded as setting the leaf"
    );
}

#[test]
fn deeply_dotted_key_should_reject_instead_of_overflowing() {
    // Review pin: canonicalization depth is bounded; a pathological
    // flat key must fail as a rejected merge, never overflow the stack.
    let deep_key = format!("{}b", "a.".repeat(1_000));
    let doc = SourceDocument::new(
        SourceOrigin::new("external"),
        BTreeMap::from([(deep_key.clone(), Value::Int(1))]),
    );
    let error = merge_layers(&[doc]).expect_err("over-deep key must reject");
    assert!(
        matches!(error, MergeError::Rejected { .. }),
        "expected rejected merge, got {error:?}"
    );

    // Moderately dotted keys still merge and resolve.
    let ok_key = format!("{}b", "a.".repeat(64));
    let doc = SourceDocument::new(
        SourceOrigin::new("external"),
        BTreeMap::from([(ok_key.clone(), Value::Int(7))]),
    );
    let merged = merge_layers(&[doc]).expect("moderate depth merges");
    assert_eq!(merged.value_at(&ok_key), Some(&Value::Int(7)));
}

#[test]
fn sole_source_should_ignore_user_project_and_environment_layers() {
    let dir = TestDir::new("verification-sole-source");
    let paths = standard_files(&dir);
    let documents = load_layers(&paths);
    let sole_path = dir.write(
        "sole.toml",
        "[server]\nhost='sole.example'\n[limits]\nburst=55\n",
    );
    let sole = TomlFileSource::with_label("sole", &sole_path)
        .load()
        .expect("sole file loads");

    let merged = LayerStack::new()
        .defaults(documents[0].clone())
        .user(documents[1].clone())
        .project(documents[2].clone())
        .environment(documents[3].clone())
        .overrides(documents[4].clone())
        .sole_source(sole)
        .merge()
        .expect("sole-source stack merges");

    let root = merged.root();
    // The sole file is the only file/environment source...
    assert_eq!(leaf(root, "server.host").as_str(), Some("sole.example"));
    assert_eq!(leaf(root, "limits.burst").as_i64(), Some(55));
    assert_eq!(
        merged.leaf_origins().get("server.host").map(|o| o.label()),
        Some("sole"),
        "sole file wins host, not the environment layer"
    );
    // ...compiled defaults still fill absent keys...
    assert_eq!(leaf(root, "server.token").as_str(), Some("fixture"));
    assert_eq!(leaf(root, "limits.rate").as_i64(), Some(10));
    assert_eq!(leaf(root, "tags").as_array().map(Vec::len), Some(1));
    // ...and explicit overrides still merge above it.
    assert_eq!(leaf(root, "server.port").as_i64(), Some(9000));
    // The ignored layers contribute no diffs at all.
    let labels: Vec<&str> = merged
        .layer_diffs()
        .iter()
        .map(|d| d.origin().label())
        .collect();
    assert_eq!(labels, ["defaults", "sole", "overrides"]);
}

#[test]
fn layer_stack_without_sole_source_should_follow_spec19_precedence() {
    let dir = TestDir::new("verification-stack");
    let paths = standard_files(&dir);
    let documents = load_layers(&paths);

    let merged = LayerStack::new()
        .defaults(documents[0].clone())
        .project(documents[2].clone())
        .overrides(documents[4].clone())
        .merge()
        .expect("stack merges");

    // Absent layers fall through; order is still defaults < project <
    // overrides, so user/workers=2 never appears anywhere.
    assert_eq!(leaf(merged.root(), "server.workers").as_i64(), Some(4));
    assert_eq!(
        leaf(merged.root(), "server.host").as_str(),
        Some("127.0.0.1")
    );
    let labels: Vec<&str> = merged
        .layer_diffs()
        .iter()
        .map(|d| d.origin().label())
        .collect();
    assert_eq!(labels, ["defaults", "project", "overrides"]);
}

#[test]
fn scalar_replacing_table_should_drop_stale_leaves() {
    let dir = TestDir::new("verification-scalar-over-table");
    let paths = standard_files(&dir);
    dir.write("overrides.toml", "server='scalar'\n");
    let merged = merge_layers(&load_layers(&paths)).expect("layers merge");

    assert_eq!(
        leaf(merged.root(), "server"),
        &Value::String("scalar".to_owned())
    );
    assert_eq!(
        merged.leaf_origins().get("server").map(|o| o.label()),
        Some("overrides")
    );
    assert!(!merged.leaf_origins().contains_key("server.port"));
    let overrides = &merged.layer_diffs()[4];
    assert_eq!(
        overrides.set().get("server"),
        Some(&Value::String("scalar".to_owned()))
    );
    for stale in [
        "server.host",
        "server.port",
        "server.token",
        "server.workers",
    ] {
        assert!(
            overrides.removed().contains(&stale.to_owned()),
            "diff must record removed leaf {stale}: {:?}",
            overrides.removed()
        );
    }
}

#[test]
fn table_replacing_scalar_should_drop_the_scalar_leaf() {
    let dir = TestDir::new("verification-table-over-scalar");
    let defaults = dir.write("defaults.toml", "server='scalar'\n");
    let project = dir.write("project.toml", "[server]\nhost='h.example'\nport=1\n");
    let layer = |label: &str, path: &Path| {
        TomlFileSource::with_label(label, path)
            .load()
            .expect("layer loads")
    };
    let merged = merge_layers(&[layer("defaults", &defaults), layer("project", &project)])
        .expect("layers merge");

    assert_eq!(
        leaf(merged.root(), "server.host").as_str(),
        Some("h.example")
    );
    assert_eq!(
        merged.leaf_origins().get("server.host").map(|o| o.label()),
        Some("project")
    );
    assert!(
        !merged.leaf_origins().contains_key("server"),
        "the replaced scalar leaf must not survive as a table origin"
    );
    let project_diff = &merged.layer_diffs()[1];
    assert!(
        project_diff.removed().contains(&"server".to_owned()),
        "diff must record the removed scalar: {:?}",
        project_diff.removed()
    );
}

#[test]
fn dotted_keys_should_canonicalize_and_written_case_should_survive() {
    let dir = TestDir::new("verification-dotted-case");
    // Unquoted dotted keys are nested tables in TOML; written case is
    // preserved as written and lookup stays case-sensitive (07.01
    // finding 8): `Server.Host` and `server.host` are parallel branches.
    let cased = dir.write(
        "cased.toml",
        "Server.Host = 'Case.example'\nserver.host = 'lower.example'\n",
    );
    let cased_doc = TomlFileSource::with_label("defaults", &cased)
        .load()
        .expect("cased file loads");
    let merged = merge_layers(&[cased_doc]).expect("layers merge");
    assert_eq!(
        merged.value_at("Server.Host"),
        Some(&Value::String("Case.example".to_owned()))
    );
    assert_eq!(
        merged.value_at("server.host"),
        Some(&Value::String("lower.example".to_owned()))
    );

    // Divergence pin: a quoted dotted key is one segment in the neutral
    // document (07.04), but the engine merge setter splits it into the
    // canonical nested path. Recorded canonicalization, not silent loss:
    // the value lands exactly at its canonical declared path.
    let quoted = dir.write("quoted.toml", "\"server.host\" = 'quoted.example'\n");
    let quoted_doc = TomlFileSource::with_label("defaults", &quoted)
        .load()
        .expect("quoted file loads");
    assert!(
        quoted_doc.root().contains_key("server.host"),
        "neutral document keeps the quoted key as one segment"
    );
    let merged = merge_layers(&[quoted_doc]).expect("layers merge");
    assert_eq!(
        merged.value_at("server.host"),
        Some(&Value::String("quoted.example".to_owned()))
    );
    assert!(
        merged.root().get("server.host").is_none(),
        "merged tree holds the canonical nested path, not the raw segment"
    );
}

#[test]
fn nested_quoted_dotted_key_should_land_at_canonical_path() {
    // Corrector pin (verifier blocker, #104 recheck): canonicalization
    // applies at every level, not only top-level engine entries.
    let dir = TestDir::new("verification-nested-dotted");
    let path = dir.write(
        "nested.toml",
        "[server]\n\"host.name\" = 'nested.example'\n",
    );
    let doc = TomlFileSource::with_label("defaults", &path)
        .load()
        .expect("nested file loads");
    let merged = merge_layers(&[doc]).expect("layers merge");
    assert_eq!(
        merged.value_at("server.host.name"),
        Some(&Value::String("nested.example".to_owned()))
    );
    assert_eq!(
        merged
            .leaf_origins()
            .get("server.host.name")
            .map(|o| o.label()),
        Some("defaults")
    );
}

#[test]
fn index_shaped_literal_key_should_not_become_an_array() {
    // Bounded-corrector pin: the engine setter parses `a[0]` as an
    // index expression; the wrapper must deliver it as the literal
    // key it is, never fabricate an array or a padding Null.
    let dir = TestDir::new("verification-index-key");
    let path = dir.write("index.toml", "\"a[0]\" = 1\n");
    let doc = TomlFileSource::with_label("defaults", &path)
        .load()
        .expect("index file loads");
    let merged = merge_layers(&[doc]).expect("layers merge");
    assert_eq!(
        merged.root().get("a"),
        None,
        "literal key must not become an array"
    );
    assert_eq!(merged.root().get("a[0]"), Some(&Value::Int(1)));
    assert_eq!(
        merged.leaf_origins().get("a[0]").map(|o| o.label()),
        Some("defaults")
    );
}

#[test]
fn index_key_override_should_restamp_only_its_literal_leaf() {
    // Companion pin: a literal `a[0]` override is a distinct leaf from
    // the array at `a`; origins and diffs must agree about each.
    let below = SourceDocument::new(
        SourceOrigin::new("defaults"),
        BTreeMap::from([(
            "a".to_owned(),
            Value::Array(vec![Value::Int(9), Value::Int(8)]),
        )]),
    );
    let above = SourceDocument::new(
        SourceOrigin::new("overrides"),
        BTreeMap::from([("a[0]".to_owned(), Value::Int(7))]),
    );
    let merged = merge_layers(&[below, above]).expect("layers merge");
    assert_eq!(
        merged.root().get("a"),
        Some(&Value::Array(vec![Value::Int(9), Value::Int(8)]))
    );
    assert_eq!(merged.root().get("a[0]"), Some(&Value::Int(7)));
    assert_eq!(
        merged.leaf_origins().get("a").map(|o| o.label()),
        Some("defaults")
    );
    assert_eq!(
        merged.leaf_origins().get("a[0]").map(|o| o.label()),
        Some("overrides")
    );
    let diff = &merged.layer_diffs()[1];
    assert!(diff.set().contains_key("a[0]"));
    assert!(!diff.set().contains_key("a"));
}

#[test]
fn unusual_key_segments_should_stay_literal_after_dot_split() {
    // Segments split only on '.'; spaces, non-ASCII, brackets and
    // empty segments are literal data, never engine grammar.
    let dir = TestDir::new("verification-weird-segments");
    let path = dir.write(
        "weird.toml",
        "\"a b.c\" = 1\n\"n.ü\" = 2\n\"a..b\" = 3\n\".a\" = 4\n[t]\n\"[x]\" = 6\n",
    );
    let doc = TomlFileSource::with_label("defaults", &path)
        .load()
        .expect("weird file loads");
    let merged = merge_layers(&[doc]).expect("layers merge");
    assert_eq!(merged.value_at("a b.c"), Some(&Value::Int(1)));
    assert_eq!(merged.value_at("n.ü"), Some(&Value::Int(2)));
    assert_eq!(merged.value_at("a..b"), Some(&Value::Int(3)));
    assert_eq!(merged.value_at(".a"), Some(&Value::Int(4)));
    assert_eq!(merged.value_at("t.[x]"), Some(&Value::Int(6)));
    for path in ["a b.c", "n.ü", "a..b", ".a", "t.[x]"] {
        assert_eq!(
            merged.leaf_origins().get(path).map(|o| o.label()),
            Some("defaults"),
            "origin for literal leaf {path}"
        );
    }
}

#[test]
fn within_document_canonical_collision_should_resolve_deterministically() {
    // A quoted "a.b" beside a table [a] b is legal TOML and legal in
    // the neutral tree, but both canonicalize to a.b. Resolution is
    // last-write-wins in sorted key order ("a" table first, then the
    // "a.b" leaf), so the quoted leaf wins and provenance agrees.
    let dir = TestDir::new("verification-collision");
    let path = dir.write("collision.toml", "\"a.b\" = 1\n[a]\nb = 2\n");
    let doc = TomlFileSource::with_label("defaults", &path)
        .load()
        .expect("collision file loads");
    let merged = merge_layers(&[doc]).expect("layers merge");
    assert_eq!(merged.value_at("a.b"), Some(&Value::Int(1)));
    assert_eq!(
        merged.leaf_origins().get("a.b").map(|o| o.label()),
        Some("defaults")
    );
    assert_eq!(
        merged.layer_diffs()[0].set().get("a.b"),
        Some(&Value::Int(1))
    );
}

#[test]
fn toml_datetime_should_extract_as_string_on_stamped_and_builtin_paths() {
    let dir = TestDir::new("verification-datetime");
    let path = dir.write("times.toml", "release = 2026-01-01T00:00:00Z\n");

    // Stamped path (production): neutral String in, neutral String out.
    let doc = TomlFileSource::with_label("defaults", &path)
        .load()
        .expect("datetime file loads");
    let merged = merge_layers(&[doc]).expect("layers merge");
    assert_eq!(
        merged.value_at("release"),
        Some(&Value::String("2026-01-01T00:00:00Z".to_owned()))
    );

    // Built-in path (comparison pin only, ADR-33 rejects it for
    // provenance): the engine's own TOML source yields the same string.
    let stem = path.with_extension("");
    let engine = config::Config::builder()
        .add_source(
            config::File::with_name(stem.to_str().expect("utf-8 stem"))
                .format(config::FileFormat::Toml),
        )
        .build()
        .expect("built-in engine source loads");
    assert_eq!(
        engine.get_string("release").expect("release extracts"),
        "2026-01-01T00:00:00Z"
    );
}

#[test]
fn mistyped_lower_layer_overridden_above_should_merge_without_error() {
    // Merge is not validation (07.12 owns that): a syntactically valid
    // but mistyped lower-layer value replaced above must not abort.
    let dir = TestDir::new("verification-bad-lower");
    let paths = standard_files(&dir);
    dir.write(
        "defaults.toml",
        "tags=['default']\n[server]\nhost='127.0.0.1'\nport='not-a-port'\nworkers=1\ntoken='fixture'\n\
         [limits]\nrate=10\nburst=20\n[[items]]\nname='base'\nweight=1\n",
    );
    let merged = merge_layers(&load_layers(&paths)).expect("layers merge");
    assert_eq!(leaf(merged.root(), "server.port"), &Value::Int(9000));
}

#[test]
fn merge_error_display_should_carry_origins_only() {
    let error = MergeError::Rejected {
        origins: vec![
            SourceOrigin::with_path("overrides", "/tmp/secret.toml"),
            SourceOrigin::new("defaults"),
        ],
    };
    let text = error.to_string();
    assert!(text.contains("overrides"), "layer context: {text}");
    assert!(text.contains("defaults"), "layer context: {text}");
    assert!(
        !text.contains(SECRET),
        "no values in merge diagnostics: {text}"
    );
    assert!(
        std::error::Error::source(&error).is_none(),
        "upstream error attached"
    );
}

#[test]
fn external_document_scalars_should_survive_the_round_trip() {
    // Null (no TOML literal), float specials, empty containers: values an
    // external adapter can produce must round-trip through the engine.
    let mut root = BTreeMap::new();
    root.insert("nothing".to_owned(), Value::Null);
    root.insert("reading".to_owned(), Value::Float(f64::NAN));
    root.insert("ceiling".to_owned(), Value::Float(f64::INFINITY));
    root.insert("empty_array".to_owned(), Value::Array(vec![]));
    root.insert("empty_table".to_owned(), Value::Table(BTreeMap::new()));
    root.insert("flag".to_owned(), Value::Bool(true));
    let doc = SourceDocument::new(SourceOrigin::new("external"), root);

    let merged = merge_layers(&[doc]).expect("external document merges");
    let root = merged.root();
    assert_eq!(leaf(root, "nothing"), &Value::Null);
    assert_eq!(leaf(root, "flag"), &Value::Bool(true));
    assert_eq!(leaf(root, "empty_array"), &Value::Array(vec![]));
    assert_eq!(
        leaf(root, "empty_table"),
        &Value::Table(BTreeMap::new()),
        "an empty table layer contributes the empty table node"
    );
    match leaf(root, "reading") {
        Value::Float(v) if v.is_nan() => {}
        other => panic!("NaN should survive, got {other:?}"),
    }
    assert_eq!(leaf(root, "ceiling"), &Value::Float(f64::INFINITY));
    assert_eq!(
        merged.leaf_origins().get("nothing").map(|o| o.label()),
        Some("external")
    );
}

#[test]
fn empty_inputs_should_merge_to_empty_without_diffs() {
    let merged = merge_layers(&[]).expect("no layers merge");
    assert!(merged.root().is_empty());
    assert!(merged.layer_diffs().is_empty());
    assert!(merged.leaf_origins().is_empty());

    let dir = TestDir::new("verification-empty-docs");
    let mut paths = Vec::new();
    for layer in LAYERS {
        paths.push(dir.write(&format!("{layer}.toml"), ""));
    }
    let merged = merge_layers(&load_layers(&paths)).expect("empty layers merge");
    assert!(merged.root().is_empty());
    assert_eq!(merged.layer_diffs().len(), LAYERS.len());
    assert!(
        merged
            .layer_diffs()
            .iter()
            .all(|d| d.set().is_empty() && d.removed().is_empty()),
        "empty documents change nothing"
    );
}
