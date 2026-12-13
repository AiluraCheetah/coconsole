//! Isolated provenance spike for the `config` crate (config-rs), Stage 07.01
//! phase 1. Not a production configuration API and not an engine selection.
//!
//! Question: does the public surface of `config` 0.15.27 expose the winning
//! source per key path after a layered merge, and what wrapper does a
//! consumer need to obtain source-level provenance (07.13)?
use config::{Config, File, FileFormat, Map, Source, Value, ValueKind};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

pub const LAYERS: [&str; 5] = ["defaults", "user", "project", "environment", "overrides"];

/// The same five-layer fixture as experiment 01-11, as TOML documents.
/// The environment layer is expressed as injected values, never process env.
pub fn toml_layers(environment: &BTreeMap<String, String>, port: Option<u16>) -> [String; 5] {
    let defaults =
        "tags=['default']\n[server]\nhost='127.0.0.1'\nport=8000\nworkers=1\ntoken='fixture'";
    let user = "tags=['user','discarded']\n[server]\nhost='user.example'\nworkers=2";
    let project = "tags=['project']\n[server]\nport=8100\nworkers=4";
    let mut env = String::from("[server]\n");
    if let Some(host) = environment.get("COCO_HOST") {
        env.push_str(&format!("host='{host}'\n"));
    }
    if let Some(token) = environment.get("COCO_TOKEN") {
        env.push_str(&format!("token='{token}'\n"));
    }
    let overrides = match port {
        Some(port) => format!("[server]\nport={port}\n"),
        None => String::new(),
    };
    [
        defaults.to_owned(),
        user.to_owned(),
        project.to_owned(),
        env,
        overrides,
    ]
}

/// Convert one TOML value to a `config` value, stamping every node with
/// `origin` when present. TOML datetimes have no `config` counterpart;
/// they are converted to their string form (see the probe in `main`).
fn convert(value: toml::Value, origin: Option<&str>) -> Value {
    let kind = match value {
        toml::Value::String(s) => ValueKind::String(s),
        toml::Value::Integer(i) => ValueKind::I64(i),
        toml::Value::Float(f) => ValueKind::Float(f),
        toml::Value::Boolean(b) => ValueKind::Boolean(b),
        toml::Value::Datetime(dt) => ValueKind::String(dt.to_string()),
        toml::Value::Array(items) => {
            ValueKind::Array(items.into_iter().map(|v| convert(v, origin)).collect())
        }
        toml::Value::Table(table) => ValueKind::Table(
            table
                .into_iter()
                .map(|(k, v)| (k, convert(v, origin)))
                .collect(),
        ),
    };
    Value::new(origin.map(ToOwned::to_owned).as_ref(), kind)
}

/// A `config::Source` over a pre-built `Map`.
///
/// Needed because `config` 0.15.27 does not implement `Source` for
/// `Map<String, Value>` (only `Config`, `Environment`, `File`, and `Vec`
/// sources exist). The default `collect_to` merges each top-level entry
/// through the path-expression setter, preserving per-value origins.
#[derive(Debug, Clone)]
pub struct StampedSource {
    map: Map<String, Value>,
}

impl StampedSource {
    pub fn new(map: Map<String, Value>) -> Self {
        Self { map }
    }
}

impl Source for StampedSource {
    fn clone_into_box(&self) -> Box<dyn Source + Send + Sync> {
        Box::new(self.clone())
    }

    fn collect(&self) -> Result<Map<String, Value>, config::ConfigError> {
        Ok(self.map.clone())
    }
}

/// Build one layer as a `config::Map`, stamping every value with `layer`.
pub fn stamped_layer(
    document: &str,
    layer: &str,
) -> Result<Map<String, Value>, config::ConfigError> {
    let parsed: toml::Value = document
        .parse::<toml::Table>()
        .map(toml::Value::Table)
        .map_err(|e| config::ConfigError::Foreign(Box::new(e)))?;
    match convert(parsed, Some(layer)).kind {
        ValueKind::Table(map) => Ok(map),
        _ => unreachable!("a TOML document converts to a table"),
    }
}

/// One retained layer recipe, so `reload()` can re-read sources
/// through the same adapters that built the first snapshot.
#[derive(Clone)]
enum LayerSpec {
    /// TOML text stamped with `layer` at load time.
    Document { layer: &'static str, text: String },
    /// TOML file read and stamped with `layer` at load time.
    File { layer: &'static str, path: PathBuf },
    /// Built-in engine file source (origins become paths).
    EngineFile { path: PathBuf },
}

/// What the builder retains for `reload()`.
struct LoaderSpec {
    layers: Vec<LayerSpec>,
    /// Reserved for typed strict-mode enforcement (07.02/07.12);
    /// the engine-level loader does not know the typed shape yet.
    strict: bool,
}

/// Redacted load failure. Upstream error text is never forwarded:
/// the engine quotes offending values and TOML lines verbatim
/// (phase-2 controls), so diagnostics here carry only the layer,
/// the file, and a line/column position when known.
#[derive(Debug)]
pub enum LoadError {
    Io {
        layer: &'static str,
        path: PathBuf,
    },
    InvalidToml {
        layer: &'static str,
        line: Option<usize>,
        column: Option<usize>,
    },
    Engine,
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io { layer, path } => {
                write!(
                    f,
                    "cannot read the {layer} configuration file {}",
                    path.display()
                )
            }
            Self::InvalidToml {
                layer,
                line,
                column,
            } => {
                let at = match (line, column) {
                    (Some(line), Some(column)) => format!(" at line {line}, column {column}"),
                    (Some(line), None) => format!(" at line {line}"),
                    _ => String::new(),
                };
                write!(f, "invalid TOML in the {layer} configuration{at}")
            }
            Self::Engine => write!(f, "the configuration engine rejected the merged layers"),
        }
    }
}

impl std::error::Error for LoadError {}

fn sanitize_parse(error: config::ConfigError, layer: &'static str, text: &str) -> LoadError {
    let (line, column) = match &error {
        config::ConfigError::Foreign(inner) => inner
            .downcast_ref::<toml::de::Error>()
            .and_then(|e| e.span())
            .map(|span| {
                let head = text.get(..span.start).unwrap_or("");
                let line = head.matches('\n').count() + 1;
                let column = head
                    .rsplit('\n')
                    .next()
                    .map_or(1, |tail| tail.chars().count() + 1);
                (Some(line), Some(column))
            })
            .unwrap_or((None, None)),
        _ => (None, None),
    };
    LoadError::InvalidToml {
        layer,
        line,
        column,
    }
}

fn load_snapshot(spec: &LoaderSpec) -> Result<Config, LoadError> {
    let _ = spec.strict; // typed enforcement belongs to extraction (07.12)
    let mut builder = Config::builder();
    for layer in spec.layers.clone() {
        match layer {
            LayerSpec::Document { layer, text } => {
                let doc =
                    stamped_layer(&text, layer).map_err(|e| sanitize_parse(e, layer, &text))?;
                builder = builder.add_source(StampedSource::new(doc));
            }
            LayerSpec::File { layer, path } => {
                let text = std::fs::read_to_string(&path).map_err(|_| LoadError::Io {
                    layer,
                    path: path.clone(),
                })?;
                let doc =
                    stamped_layer(&text, layer).map_err(|e| sanitize_parse(e, layer, &text))?;
                builder = builder.add_source(StampedSource::new(doc));
            }
            LayerSpec::EngineFile { path } => {
                let stem = path.with_extension("");
                let stem = stem.to_str().ok_or_else(|| LoadError::Io {
                    layer: "engine",
                    path: path.clone(),
                })?;
                builder = builder.add_source(File::with_name(stem).format(FileFormat::Toml));
            }
        }
    }
    builder.build().map_err(|_| LoadError::Engine)
}

/// Composition-time builder. Consumed by `build()`: it exists to
/// assemble the layer recipes once, eagerly, before the snapshot
/// is registered and frozen. Handlers never see this type.
#[derive(Default)]
pub struct ConfigBuilder {
    layers: Vec<LayerSpec>,
    strict: bool,
}

impl ConfigBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a TOML document layer, lowest precedence first.
    pub fn layer_document(mut self, layer: &'static str, text: impl Into<String>) -> Self {
        self.layers.push(LayerSpec::Document {
            layer,
            text: text.into(),
        });
        self
    }

    /// Append a TOML file layer, read and stamped at load time.
    pub fn layer_file(mut self, layer: &'static str, path: impl Into<PathBuf>) -> Self {
        self.layers.push(LayerSpec::File {
            layer,
            path: path.into(),
        });
        self
    }

    /// Append a built-in engine file layer (provenance by path).
    pub fn engine_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.layers
            .push(LayerSpec::EngineFile { path: path.into() });
        self
    }

    pub fn strict(mut self, strict: bool) -> Self {
        self.strict = strict;
        self
    }

    /// Load eagerly and produce the singleton handle. On failure no
    /// snapshot exists and composition must abort.
    pub fn build(self) -> Result<LoadedConfig, LoadError> {
        let spec = LoaderSpec {
            layers: self.layers,
            strict: self.strict,
        };
        let snapshot = load_snapshot(&spec)?;
        Ok(LoadedConfig {
            current: RwLock::new(Arc::new(snapshot)),
            spec,
        })
    }
}

/// Read five real TOML files and build the stamped-wrapper config from
/// them, in `LAYERS` order. Reading and stamping happen in the wrapper;
/// `config` itself only merges and deserializes.
pub fn stamped_config_from_files(paths: &[PathBuf]) -> Result<LoadedConfig, LoadError> {
    assert_eq!(paths.len(), LAYERS.len());
    let mut builder = ConfigBuilder::new();
    for (path, layer) in paths.iter().zip(LAYERS) {
        builder = builder.layer_file(layer, path.clone());
    }
    builder.build()
}

/// Build a config from five real TOML files through the built-in
/// `File::with_name` source, in `LAYERS` order. Origins become file
/// paths (see `layer_of_origin`); defaults get no special treatment.
pub fn file_config_from_paths(paths: &[PathBuf]) -> Result<LoadedConfig, LoadError> {
    assert_eq!(paths.len(), LAYERS.len());
    let mut builder = ConfigBuilder::new();
    for path in paths {
        builder = builder.engine_file(path.clone());
    }
    builder.build()
}

/// Map a raw `Value::origin()` string back to a layer name: a stamped
/// layer name passes through, `"the environment"` maps to the
/// environment layer, and a file path is compared by canonical path
/// against `paths` (built-in file origins are cwd-relative).
pub fn layer_of_origin(origin: &str, paths: &[PathBuf]) -> Option<&'static str> {
    if LAYERS.contains(&origin) {
        return LAYERS.iter().find(|layer| **layer == origin).copied();
    }
    if origin == "the environment" {
        return Some("environment");
    }
    let candidate = Path::new(origin);
    let resolved = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(candidate)
    };
    let resolved = resolved.canonicalize().ok()?;
    for (path, layer) in paths.iter().zip(LAYERS) {
        if path.canonicalize().ok().as_ref() == Some(&resolved) {
            return Some(layer);
        }
    }
    None
}

/// Build one layer as a `config::Map` with no origin stamps.
pub fn unstamped_layer(document: &str) -> Result<Map<String, Value>, config::ConfigError> {
    let parsed: toml::Value = document
        .parse::<toml::Table>()
        .map(toml::Value::Table)
        .map_err(|e| config::ConfigError::Foreign(Box::new(e)))?;
    match convert(parsed, None).kind {
        ValueKind::Table(map) => Ok(map),
        _ => unreachable!("a TOML document converts to a table"),
    }
}

/// The wrapper candidate: each layer enters `config` as a `Map` whose values
/// carry the layer name as their origin (via `Value::new`).
pub fn stamped_config(
    environment: &BTreeMap<String, String>,
    port: Option<u16>,
) -> Result<LoadedConfig, LoadError> {
    let mut builder = ConfigBuilder::new();
    for (document, layer) in toml_layers(environment, port).iter().zip(LAYERS) {
        builder = builder.layer_document(layer, document.clone());
    }
    builder.build()
}

/// Walk the public `Config.cache` tree recording `Value::origin()` per path,
/// including table nodes. The root itself is not recorded.
pub fn walk_origins(value: &Value, at: &str, out: &mut BTreeMap<String, Option<String>>) {
    if !at.is_empty() {
        out.insert(at.to_owned(), value.origin().map(ToOwned::to_owned));
    }
    if let ValueKind::Table(map) = &value.kind {
        for (name, child) in map {
            let key = if at.is_empty() {
                name.clone()
            } else {
                format!("{at}.{name}")
            };
            walk_origins(child, &key, out);
        }
    }
}

/// Origin per path for a built `config`, read only through the public cache.
pub fn origins_of(config: &Config) -> BTreeMap<String, Option<String>> {
    let mut out = BTreeMap::new();
    walk_origins(&config.cache, "", &mut out);
    out
}

/// Leaf values of a tree as `path -> kind debug`, for snapshot diffing.
/// Tables recurse; arrays and scalars are leaves.
pub fn leaf_kinds(value: &Value, at: &str, out: &mut BTreeMap<String, String>) {
    match &value.kind {
        ValueKind::Table(map) => {
            for (name, child) in map {
                let key = if at.is_empty() {
                    name.clone()
                } else {
                    format!("{at}.{name}")
                };
                leaf_kinds(child, &key, out);
            }
        }
        kind => {
            out.insert(at.to_owned(), format!("{kind:?}"));
        }
    }
}

/// The fallback candidate (07.11 sketch): rebuild cumulatively, one layer at
/// a time, and attribute each leaf to the layer whose addition last changed
/// or introduced it.
pub fn snapshot_diff_origins(
    environment: &BTreeMap<String, String>,
    port: Option<u16>,
) -> Result<BTreeMap<String, &'static str>, config::ConfigError> {
    let documents = toml_layers(environment, port);
    let mut previous: BTreeMap<String, String> = BTreeMap::new();
    let mut origins: BTreeMap<String, &'static str> = BTreeMap::new();
    for (index, layer) in LAYERS.iter().enumerate() {
        let mut builder = Config::builder();
        for document in &documents[..=index] {
            builder = builder.add_source(StampedSource::new(unstamped_layer(document)?));
        }
        let config = builder.build()?;
        let mut leaves = BTreeMap::new();
        leaf_kinds(&config.cache, "", &mut leaves);
        for (path, kind) in &leaves {
            if previous.get(path) != Some(kind) {
                origins.insert(path.clone(), layer);
            }
        }
        origins.retain(|path, _| leaves.contains_key(path));
        previous = leaves;
    }
    Ok(origins)
}

/// A value located by path, together with the origin the engine
/// recorded for it. Owned, because the snapshot lives behind the
/// handle's lock and may be swapped by `reload()` at any time.
/// This is the raw escape hatch under the uniform typed retrieval
/// (`get::<T>`): every path — scalar, array, or table — comes back
/// through this one shape, so origin can never be silently dropped.
pub struct LocatedValue {
    pub value: Value,
    /// Raw engine origin (`Value::origin()`); `None` for table nodes
    /// and unstamped values.
    pub origin: Option<String>,
}

/// Loaded configuration handle: the singleton registered once per
/// composed application. Identity is stable for the application's
/// life; the snapshot inside can be swapped by `reload()`.
/// Retrieval is a method on this type — `config.get::<T>()` —
/// matching the engine's call shape. An extension trait cannot
/// provide that method: the engine type's inherent `get` always
/// wins method resolution (verified by probe), and its error type
/// quotes offending values.
pub struct LoadedConfig {
    current: RwLock<Arc<Config>>,
    spec: LoaderSpec,
}

impl std::fmt::Debug for LoadedConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoadedConfig").finish_non_exhaustive()
    }
}

impl LoadedConfig {
    /// The current immutable engine snapshot (escape hatch for
    /// engine-level probes and tests).
    pub fn snapshot(&self) -> Arc<Config> {
        match self.current.read() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Unwrap into an owned engine configuration cloned from the
    /// current snapshot.
    pub fn into_inner(self) -> Config {
        self.snapshot().as_ref().clone()
    }

    /// Re-read all retained sources and revalidate off to the side.
    /// On success the new snapshot replaces the old atomically; on
    /// failure the previous snapshot stays in effect.
    pub fn reload(&self) -> Result<(), LoadError> {
        let fresh = load_snapshot(&self.spec)?;
        let mut guard = self.current.write().map_err(|_| LoadError::Engine)?;
        *guard = Arc::new(fresh);
        Ok(())
    }

    /// Resolve a dotted path (`"server.port"`, `""` for the root)
    /// against the current snapshot. Lookup is case-sensitive,
    /// matching the engine; a missing path or a path through a
    /// scalar yields `None`.
    pub fn value_at(&self, path: &str) -> Option<LocatedValue> {
        let snapshot = self.snapshot();
        let mut current = &snapshot.cache;
        if !path.is_empty() {
            for part in path.split('.') {
                match &current.kind {
                    ValueKind::Table(map) => current = map.get(part)?,
                    _ => return None,
                }
            }
        }
        Some(LocatedValue {
            value: current.clone(),
            origin: current.origin().map(ToOwned::to_owned),
        })
    }

    /// Origin of a path: outer `None` = path does not exist; inner
    /// `None` = the path exists but carries no origin (a table
    /// node, or a value from an unstamped source).
    pub fn source_of(&self, path: &str) -> Option<Option<String>> {
        self.value_at(path).map(|located| located.origin)
    }

    /// Typed retrieval of the whole configuration. Takes no path:
    /// with nothing defined, the root is assumed.
    pub fn get<T>(&self) -> Result<T, RetrieveError>
    where
        T: serde::de::DeserializeOwned,
    {
        self.get_at("")
    }

    /// Typed retrieval at an explicit path. The given string is
    /// searched as-is (`"server.port"`, `"tags"`, ...). Every type —
    /// scalar, collection, or subtree struct — is read through this
    /// one generic; there are no per-type getters.
    pub fn get_at<T>(&self, path: &str) -> Result<T, RetrieveError>
    where
        T: serde::de::DeserializeOwned,
    {
        let located = self.value_at(path).ok_or_else(|| RetrieveError::Missing {
            path: path.to_owned(),
        })?;
        let origin = located.origin.clone();
        located
            .value
            .try_deserialize::<T>()
            .map_err(|_| RetrieveError::Type {
                path: path.to_owned(),
                expected: std::any::type_name::<T>(),
                origin,
            })
    }
}

/// Failure of homogeneous typed retrieval. Messages are rebuilt from
/// path, expected type, and origin only — upstream error text, which
/// quotes offending values, is never forwarded.
#[derive(Debug)]
pub enum RetrieveError {
    Missing {
        path: String,
    },
    Type {
        path: String,
        expected: &'static str,
        origin: Option<String>,
    },
}

impl std::fmt::Display for RetrieveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing { path } => {
                let shown = if path.is_empty() { "<root>" } else { path };
                write!(f, "no configuration value at '{shown}'")
            }
            Self::Type {
                path,
                expected,
                origin,
            } => {
                let shown = if path.is_empty() { "<root>" } else { path };
                let where_from = origin
                    .as_deref()
                    .map_or_else(String::new, |o| format!(" (from {o})"));
                write!(
                    f,
                    "configuration value at '{shown}' is not a {expected}{where_from}"
                )
            }
        }
    }
}

impl std::error::Error for RetrieveError {}

/// Typed fixture struct for the `Config::try_from` control probe.
#[derive(Serialize)]
pub struct TypedFixture {
    pub server: TypedServer,
}

#[derive(Serialize)]
pub struct TypedServer {
    pub host: String,
    pub port: u16,
}

#[cfg(test)]
mod tests {
    use super::*;
    use config::{Environment, File, FileFormat};

    fn fixture_env() -> BTreeMap<String, String> {
        BTreeMap::from([
            ("COCO_HOST".to_owned(), "env.example".to_owned()),
            ("COCO_TOKEN".to_owned(), "env-secret".to_owned()),
        ])
    }

    fn leaf_origins(config: &Config) -> BTreeMap<String, Option<String>> {
        origins_of(config)
            .into_iter()
            .filter(|(path, _)| {
                // Leaves only: table nodes are exercised separately.
                let mut current = &config.cache;
                for part in path.split('.') {
                    match &current.kind {
                        ValueKind::Table(map) => {
                            current = &map[part];
                        }
                        _ => return true,
                    }
                }
                !matches!(current.kind, ValueKind::Table(_))
            })
            .collect()
    }

    #[test]
    fn stamped_layers_preserve_leaf_origins_through_merge() {
        let config = stamped_config(&fixture_env(), Some(9000)).unwrap();
        let origins = leaf_origins(&config.snapshot());
        assert_eq!(origins["server.host"], Some("environment".to_owned()));
        assert_eq!(origins["server.port"], Some("overrides".to_owned()));
        assert_eq!(origins["server.token"], Some("environment".to_owned()));
        assert_eq!(origins["server.workers"], Some("project".to_owned()));
        assert_eq!(origins["tags"], Some("project".to_owned()));
    }

    #[test]
    fn table_node_origin_is_none_after_merge() {
        // The merge setter creates intermediate tables with no origin and
        // merges later tables into the existing node without restamping it,
        // so a table path has no single winning source.
        let config = stamped_config(&fixture_env(), Some(9000)).unwrap();
        assert_eq!(origins_of(&config.snapshot())["server"], None);
    }

    #[test]
    fn scalar_replacing_table_drops_child_origins() {
        let mut builder = Config::builder();
        builder = builder.add_source(StampedSource::new(
            stamped_layer("[server]\nhost='h'\nport=1\n", "defaults").unwrap(),
        ));
        builder = builder.add_source(StampedSource::new(
            stamped_layer("server='scalar'\n", "user").unwrap(),
        ));
        let origins = origins_of(&builder.build().unwrap());
        assert_eq!(origins.len(), 1);
        assert_eq!(origins["server"], Some("user".to_owned()));
    }

    #[test]
    fn table_replacing_scalar_starts_with_no_table_origin() {
        let mut builder = Config::builder();
        builder = builder.add_source(StampedSource::new(
            stamped_layer("server='scalar'\n", "defaults").unwrap(),
        ));
        builder = builder.add_source(StampedSource::new(
            stamped_layer("[server]\nhost='h'\n", "user").unwrap(),
        ));
        let origins = origins_of(&builder.build().unwrap());
        assert_eq!(origins["server"], None);
        assert_eq!(origins["server.host"], Some("user".to_owned()));
    }

    #[test]
    fn snapshot_diff_matches_stamped_origins_on_fixture() {
        let diff = snapshot_diff_origins(&fixture_env(), Some(9000)).unwrap();
        let config = stamped_config(&fixture_env(), Some(9000)).unwrap();
        for (path, origin) in leaf_origins(&config.snapshot()) {
            assert_eq!(diff[path.as_str()], origin.unwrap().as_str());
        }
    }

    #[test]
    fn snapshot_diff_misattributes_equal_value_override_control() {
        // Intentional control: the override repeats the project value, so a
        // snapshot diff cannot see the change and attributes the leaf to
        // the wrong layer, while stamped origins attribute it correctly.
        let diff = snapshot_diff_origins(&fixture_env(), Some(8100)).unwrap();
        assert_eq!(diff["server.port"], "project");
        let config = stamped_config(&fixture_env(), Some(8100)).unwrap();
        assert_eq!(
            origins_of(&config.snapshot())["server.port"],
            Some("overrides".to_owned())
        );
    }

    #[test]
    fn try_from_control_has_no_origins() {
        let typed = TypedFixture {
            server: TypedServer {
                host: "typed.example".to_owned(),
                port: 1234,
            },
        };
        let config = Config::try_from(&typed).unwrap();
        assert!(origins_of(&config).values().all(Option::is_none));
    }

    #[test]
    fn builtin_setters_and_from_str_stamp_no_origins() {
        let documents = toml_layers(&fixture_env(), None);
        let mut builder = Config::builder();
        builder = builder.set_default("server.token", "fixture").unwrap();
        let config = builder
            .add_source(File::from_str(&documents[1], FileFormat::Toml))
            .set_override("server.port", 9000_i64)
            .unwrap()
            .build()
            .unwrap();
        let origins = origins_of(&config);
        // Winning leaves from set_default, File::from_str, and set_override.
        assert_eq!(origins["server.token"], None);
        assert_eq!(origins["server.host"], None);
        assert_eq!(origins["server.port"], None);
    }

    #[test]
    #[allow(unsafe_code)] // unique-prefix env vars, see SAFETY note inside
    fn environment_source_origin_is_the_environment() {
        // SAFETY: the prefix is unique to this test, so no parallel test in
        // this binary reads or writes these variables.
        unsafe {
            std::env::set_var("COCO_SPKT_SERVER__HOST", "env.example");
            std::env::set_var("COCO_SPKT_SERVER__PORT", "9000");
        }
        let config = Config::builder()
            .add_source(
                Environment::with_prefix("COCO_SPKT")
                    .prefix_separator("_")
                    .separator("__")
                    .try_parsing(true),
            )
            .build()
            .unwrap();
        let origins = origins_of(&config);
        assert_eq!(origins["server.host"], Some("the environment".to_owned()));
        assert_eq!(origins["server.port"], Some("the environment".to_owned()));
        assert_eq!(config.get_int("server.port").unwrap(), 9000);
        unsafe {
            std::env::remove_var("COCO_SPKT_SERVER__HOST");
            std::env::remove_var("COCO_SPKT_SERVER__PORT");
        }
    }

    #[test]
    fn flat_dotted_key_splits_and_preserves_case() {
        let flat: Map<String, Value> = Map::from([(
            "Server.Host".to_owned(),
            Value::new(
                Some(&"defaults".to_owned()),
                ValueKind::String("flat.example".into()),
            ),
        )]);
        let config = Config::builder()
            .add_source(StampedSource::new(flat))
            .build()
            .unwrap();
        let origins = origins_of(&config);
        assert_eq!(origins["Server"], None);
        assert_eq!(origins["Server.Host"], Some("defaults".to_owned()));
        // Cache keys keep their written case; path lookup is case-sensitive.
        assert!(config.get_string("server.host").is_err());
        assert_eq!(config.get_string("Server.Host").unwrap(), "flat.example");
    }

    #[test]
    fn datetime_converts_to_string_like_the_builtin_toml_source() {
        let layer = stamped_layer("when=2026-01-01T00:00:00Z\n", "defaults").unwrap();
        let config = Config::builder()
            .add_source(StampedSource::new(layer))
            .build()
            .unwrap();
        assert_eq!(config.get_string("when").unwrap(), "2026-01-01T00:00:00Z");
        assert_eq!(origins_of(&config)["when"], Some("defaults".to_owned()));
    }

    #[test]
    fn raw_value_at_returns_value_and_origin_together() {
        let config = stamped_config(&fixture_env(), Some(9000)).unwrap();

        let host = config.value_at("server.host").unwrap();
        assert_eq!(host.value.kind, ValueKind::String("env.example".into()));
        assert_eq!(host.origin.as_deref(), Some("environment"));

        let port = config.value_at("server.port").unwrap();
        assert_eq!(port.value.kind, ValueKind::I64(9000));
        assert_eq!(port.origin.as_deref(), Some("overrides"));

        let tags = config.value_at("tags").unwrap();
        assert!(matches!(tags.value.kind, ValueKind::Array(_)));
        assert_eq!(tags.origin.as_deref(), Some("project"));

        // Table node: value present, origin honestly absent.
        let server = config.value_at("server").unwrap();
        assert!(matches!(server.value.kind, ValueKind::Table(_)));
        assert_eq!(server.origin, None);

        assert!(config.value_at("server.nope").is_none());
        assert!(config.value_at("server.host.deeper").is_none());

        // source_of separates missing path from unstamped node.
        assert_eq!(
            config.source_of("server.port"),
            Some(Some("overrides".to_owned()))
        );
        assert_eq!(config.source_of("server"), Some(None));
        assert_eq!(config.source_of("nope"), None);
    }

    #[test]
    fn uniform_get_covers_scalars_collections_subtree_and_root() {
        use serde::Deserialize;

        #[derive(Debug, Deserialize, PartialEq)]
        struct Server {
            host: String,
            port: u16,
            workers: u8,
            token: String,
        }
        #[derive(Debug, Deserialize, PartialEq)]
        struct Root {
            server: Server,
            tags: Vec<String>,
        }

        let config = stamped_config(&fixture_env(), Some(9000)).unwrap();

        // One uniform form for every kind of retrieval.
        assert_eq!(
            config.get_at::<String>("server.host").unwrap(),
            "env.example"
        );
        assert_eq!(config.get_at::<u16>("server.port").unwrap(), 9000);
        assert!(config.get_at::<u16>("server.host").is_err());
        assert_eq!(
            config.get_at::<Vec<String>>("tags").unwrap(),
            vec!["project".to_owned()]
        );

        let server: Server = config.get_at("server").unwrap();
        assert_eq!(server.port, 9000);
        assert_eq!(server.host, "env.example");

        let root: Root = config.get().unwrap();
        assert_eq!(
            root,
            Root {
                server,
                tags: vec!["project".to_owned()]
            }
        );

        assert!(matches!(
            config.get_at::<Server>("nope"),
            Err(RetrieveError::Missing { .. })
        ));
    }

    #[test]
    fn uniform_get_error_never_quotes_the_value() {
        use serde::Deserialize;

        #[derive(Debug, Deserialize)]
        #[allow(dead_code)] // the field exists to fail deserialization
        struct Server {
            port: u16,
        }

        let layers = [
            ("[server]\nport=8000\n", "defaults"),
            ("[server]\nport='sentinel-secret-port'\n", "overrides"),
        ];
        let mut builder = ConfigBuilder::new();
        for (document, layer) in layers {
            builder = builder.layer_document(layer, document);
        }
        let config = builder.build().unwrap();

        // Subtree failure: redacted, but a table node carries no origin,
        // so the leaf that failed cannot be named from the node alone.
        let error = config.get_at::<Server>("server").unwrap_err();
        let text = format!("{error}");
        assert!(!text.contains("sentinel-secret-port"), "leak: {text}");
        assert!(text.contains("server"), "context: {text}");

        // Leaf failure: the located leaf does carry its origin.
        let error = config.get_at::<u16>("server.port").unwrap_err();
        let text = format!("{error}");
        assert!(!text.contains("sentinel-secret-port"), "leak: {text}");
        assert!(text.contains("server.port"), "context: {text}");
        assert!(text.contains("overrides"), "origin context: {text}");
    }
}
