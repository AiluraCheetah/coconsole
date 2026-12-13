//! SPEC-19 conformance fixtures over real files (07.01 phase 2).
//!
//! Two tests are intentional controls: their names say so, and they pin
//! observed behavior that a production wrapper must correct (raw
//! upstream error text is not redaction-safe).
use coconsole_poc_config_provenance::{
    LAYERS, StampedSource, file_config_from_paths, layer_of_origin, origins_of,
    stamped_config_from_files,
};
use config::{Config, Environment};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Deserialize, PartialEq)]
struct AppConfig {
    server: Server,
    tags: Vec<String>,
    limits: Limits,
    items: Vec<Item>,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Server {
    host: String,
    port: u16,
    workers: u32,
    token: String,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Limits {
    rate: u32,
    burst: u32,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Item {
    name: String,
    weight: u32,
}

struct TempFiles {
    dir: PathBuf,
}

impl TempFiles {
    fn new(test: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("coconsole-0701-{}-{}", test, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    fn write(&self, name: &str, content: &str) -> PathBuf {
        let path = self.dir.join(name);
        std::fs::write(&path, content).unwrap();
        path
    }

    fn paths(&self, names: [&str; 5]) -> Vec<PathBuf> {
        names.iter().map(|n| self.dir.join(n)).collect()
    }
}

impl Drop for TempFiles {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The five-layer real-file fixture. Returned paths are in `LAYERS` order.
fn standard_files(files: &TempFiles) -> Vec<PathBuf> {
    files.write(
        "defaults.toml",
        "tags=['default']\n\
         [server]\nhost='127.0.0.1'\nport=8000\nworkers=1\ntoken='fixture'\n\
         [limits]\nrate=10\nburst=20\n\
         [[items]]\nname='base'\nweight=1\n",
    );
    files.write(
        "user.toml",
        "tags=['user','discarded']\n[server]\nhost='user.example'\nworkers=2\n",
    );
    files.write(
        "project.toml",
        "tags=['project']\n[server]\nport=8100\nworkers=4\n\
         [limits]\nburst=99\n\
         [[items]]\nname='project'\nweight=3\n",
    );
    files.write(
        "environment.toml",
        "[server]\nhost='env.example'\ntoken='env-secret'\n",
    );
    files.write("overrides.toml", "[server]\nport=9000\n");
    files.paths([
        "defaults.toml",
        "user.toml",
        "project.toml",
        "environment.toml",
        "overrides.toml",
    ])
}

#[test]
fn spec19_precedence_recursive_merge_and_array_replacement_real_files() {
    let files = TempFiles::new("precedence");
    let paths = standard_files(&files);
    let config = file_config_from_paths(&paths).unwrap();
    let typed: AppConfig = config.get().unwrap();
    assert_eq!(typed.server.host, "env.example");
    assert_eq!(typed.server.port, 9000);
    assert_eq!(typed.server.workers, 4);
    assert_eq!(typed.server.token, "env-secret");
    // Recursive table merge: rate survives from defaults, burst overridden.
    assert_eq!(typed.limits.rate, 10);
    assert_eq!(typed.limits.burst, 99);
    // Arrays replace rather than concatenate, including arrays of tables.
    assert_eq!(typed.tags, ["project"]);
    assert_eq!(typed.items.len(), 1);
    assert_eq!(typed.items[0].name, "project");
}

#[test]
fn spec19_provenance_over_real_files_stamped_wrapper() {
    let files = TempFiles::new("prov-stamped");
    let paths = standard_files(&files);
    let config = stamped_config_from_files(&paths).unwrap();
    let origins = origins_of(&config.snapshot());
    assert_eq!(origins["server.host"].as_deref(), Some("environment"));
    assert_eq!(origins["server.port"].as_deref(), Some("overrides"));
    assert_eq!(origins["server.workers"].as_deref(), Some("project"));
    assert_eq!(origins["server.token"].as_deref(), Some("environment"));
    assert_eq!(origins["limits.rate"].as_deref(), Some("defaults"));
    assert_eq!(origins["limits.burst"].as_deref(), Some("project"));
    assert_eq!(origins["tags"].as_deref(), Some("project"));
    assert_eq!(origins["items"].as_deref(), Some("project"));
}

#[test]
fn spec19_provenance_builtin_files_maps_paths_to_layers() {
    let files = TempFiles::new("prov-builtin");
    let paths = standard_files(&files);
    let config = file_config_from_paths(&paths).unwrap();
    let origins = origins_of(&config.snapshot());
    let mapped: std::collections::BTreeMap<String, Option<&str>> = origins
        .iter()
        .filter_map(|(path, origin)| {
            origin
                .as_deref()
                .map(|raw| (path.clone(), layer_of_origin(raw, &paths)))
        })
        .collect();
    assert_eq!(mapped["server.host"], Some("environment"));
    assert_eq!(mapped["server.port"], Some("overrides"));
    assert_eq!(mapped["server.workers"], Some("project"));
    assert_eq!(mapped["limits.rate"], Some("defaults"));
    assert_eq!(mapped["tags"], Some("project"));
}

#[test]
fn spec19_bad_lower_layer_value_overridden_above_still_loads() {
    let files = TempFiles::new("bad-lower");
    let paths = standard_files(&files);
    // Rewrite defaults with a syntactically valid but mistyped port.
    files.write(
        "defaults.toml",
        "tags=['default']\n[server]\nhost='127.0.0.1'\nport='not-a-port'\nworkers=1\ntoken='fixture'\n\
         [limits]\nrate=10\nburst=20\n[[items]]\nname='base'\nweight=1\n",
    );
    let config = stamped_config_from_files(&paths).unwrap();
    let typed: AppConfig = config.get().unwrap();
    assert_eq!(typed.server.port, 9000);
}

#[test]
fn spec19_bad_effective_type_error_leaks_value_control() {
    // INTENTIONAL CONTROL: pins the observed leak. A production wrapper
    // must rebuild this diagnostic, never forward upstream Display text.
    let files = TempFiles::new("bad-effective");
    let paths = standard_files(&files);
    files.write("overrides.toml", "[server]\nport='sentinel-secret-port'\n");
    let config = stamped_config_from_files(&paths).unwrap();
    // Control: the upstream engine error quotes the offending value.
    let upstream = config
        .snapshot()
        .as_ref()
        .clone()
        .try_deserialize::<AppConfig>()
        .unwrap_err();
    let text = format!("{upstream}");
    assert!(text.contains("sentinel-secret-port"), "control: {text}");
    assert!(text.contains("server.port"), "control: {text}");
    // The wrapper's uniform get rebuilds the diagnostic redacted.
    let wrapped = config.get::<AppConfig>().unwrap_err();
    let text = format!("{wrapped}");
    assert!(!text.contains("sentinel-secret-port"), "leak: {text}");
}

#[test]
fn spec19_syntax_error_quotes_the_offending_line_control() {
    // INTENTIONAL CONTROL: pins the observed leak. A malformed secret
    // line is quoted verbatim by the upstream TOML error display.
    let files = TempFiles::new("syntax-error");
    let paths = standard_files(&files);
    files.write(
        "user.toml",
        "[server]\ntoken = 'sentinel-secret-token\nport = 1\n",
    );
    // Control: the upstream engine error quotes the offending line.
    let stem = paths[1].with_extension("");
    let upstream = Config::builder()
        .add_source(
            config::File::with_name(stem.to_str().unwrap()).format(config::FileFormat::Toml),
        )
        .build()
        .unwrap_err();
    let text = format!("{upstream}");
    assert!(text.contains("sentinel-secret-token"), "control: {text}");
    // The builder boundary rebuilds the diagnostic redacted.
    let error = stamped_config_from_files(&paths).unwrap_err();
    let text = format!("{error}");
    assert!(!text.contains("sentinel-secret-token"), "leak: {text}");
    assert!(text.contains("user"), "layer context: {text}");
}

#[test]
#[allow(unsafe_code)] // unique-prefix env vars, see SAFETY note inside
fn spec19_environment_mapping_coercion_precedence_and_empty() {
    // SAFETY: the prefix is unique to this test, so no parallel test in
    // this binary reads or writes these variables.
    unsafe {
        std::env::set_var("COCO_FX_SERVER__HOST", "env.example");
        std::env::set_var("COCO_FX_SERVER__PORT", "9100");
        std::env::set_var("COCO_FX_SERVER__TOKEN", "");
        std::env::set_var("COCO_FX_LIMITS__RATE", "42");
    }
    let defaults = coconsole_poc_config_provenance::stamped_layer(
        "tags=['default']\n[server]\nhost='127.0.0.1'\nport=8000\nworkers=1\ntoken='fixture'\n\
         [limits]\nrate=10\nburst=20\n",
        "defaults",
    )
    .unwrap();
    let overrides =
        coconsole_poc_config_provenance::stamped_layer("[server]\nport=9000\n", "overrides")
            .unwrap();
    let config = Config::builder()
        .add_source(StampedSource::new(defaults))
        .add_source(
            Environment::with_prefix("COCO_FX")
                .prefix_separator("_")
                .separator("__")
                .try_parsing(true),
        )
        .add_source(StampedSource::new(overrides))
        .build()
        .unwrap();
    assert_eq!(config.get_string("server.host").unwrap(), "env.example");
    // Explicit override still beats the environment.
    assert_eq!(config.get_int("server.port").unwrap(), 9000);
    // Empty is present, not fall-through.
    assert_eq!(config.get_string("server.token").unwrap(), "");
    // try_parsing coerces numeric text.
    assert_eq!(config.get_int("limits.rate").unwrap(), 42);
    let origins = origins_of(&config);
    assert_eq!(origins["server.host"], Some("the environment".to_owned()));
    assert_eq!(origins["server.port"], Some("overrides".to_owned()));
    unsafe {
        std::env::remove_var("COCO_FX_SERVER__HOST");
        std::env::remove_var("COCO_FX_SERVER__PORT");
        std::env::remove_var("COCO_FX_SERVER__TOKEN");
        std::env::remove_var("COCO_FX_LIMITS__RATE");
    }
}

#[test]
fn spec19_dotted_and_quoted_keys_become_nested_paths() {
    let files = TempFiles::new("dotted");
    let dotted = files.write(
        "dotted.toml",
        "server.host = 'dotted.example'\n[limits]\nrate = 1\nburst = 2\n",
    );
    let config = file_config_from_paths(&[
        dotted.clone(),
        dotted.clone(),
        dotted.clone(),
        dotted.clone(),
        dotted,
    ])
    .unwrap();
    assert_eq!(
        config.get_at::<String>("server.host").unwrap(),
        "dotted.example"
    );

    let quoted = files.write(
        "quoted.toml",
        "\"server.host\" = 'quoted.example'\n[limits]\nrate = 1\nburst = 2\n",
    );
    let config = file_config_from_paths(&[
        quoted.clone(),
        quoted.clone(),
        quoted.clone(),
        quoted.clone(),
        quoted,
    ])
    .unwrap();
    // A quoted dotted key is indistinguishable from a nested path: the
    // merge setter splits on '.'.
    assert_eq!(
        config.get_at::<String>("server.host").unwrap(),
        "quoted.example"
    );
}

#[test]
fn spec19_unknown_fields_datetime_and_empty_containers() {
    let files = TempFiles::new("unknown");
    files.write(
        "defaults.toml",
        "tags=['default']\nrelease=2026-01-01T00:00:00Z\nunknown_key='kept-by-store-only'\n\
         [server]\nhost='127.0.0.1'\nport=8000\nworkers=1\ntoken='fixture'\n\
         [limits]\nrate=10\nburst=20\n\
         [future]\nnested=true\n\
         [[items]]\nname='base'\nweight=1\n",
    );
    files.write("user.toml", "tags=[]\n");
    files.write("project.toml", "[limits]\n");
    files.write("environment.toml", "");
    files.write("overrides.toml", "");
    let paths = files.paths([
        "defaults.toml",
        "user.toml",
        "project.toml",
        "environment.toml",
        "overrides.toml",
    ]);
    let config = stamped_config_from_files(&paths).unwrap();

    #[derive(Debug, Deserialize, PartialEq)]
    struct Mini {
        server: Server,
        tags: Vec<String>,
        limits: Limits,
        items: Vec<Item>,
        release: String,
    }
    // Unknown fields are ignored at load; datetime extracts as string.
    let typed: Mini = config.get().unwrap();
    assert_eq!(typed.release, "2026-01-01T00:00:00Z");
    // Empty array from a higher layer replaces the default array.
    assert!(typed.tags.is_empty());
    // An empty table merge leaves lower leaves untouched.
    assert_eq!(typed.limits.rate, 10);
    assert_eq!(typed.limits.burst, 20);
}

#[test]
fn spec19_scalar_replacing_table_fails_typed_extraction() {
    let files = TempFiles::new("scalar-replace");
    let paths = standard_files(&files);
    files.write("overrides.toml", "server='scalar'\n");
    let config = stamped_config_from_files(&paths).unwrap();
    assert_eq!(
        origins_of(&config.snapshot())["server"].as_deref(),
        Some("overrides")
    );
    assert!(config.get::<AppConfig>().is_err());
}

#[test]
fn spec19_reload_swaps_snapshot_and_keeps_previous_on_failure() {
    let files = TempFiles::new("reload");
    let paths = standard_files(&files);
    let config = stamped_config_from_files(&paths).unwrap();
    assert_eq!(config.get_at::<u16>("server.port").unwrap(), 9000);

    // A successful reload re-reads the retained sources and swaps.
    files.write("overrides.toml", "[server]\nport=1234\n");
    config.reload().unwrap();
    assert_eq!(config.get_at::<u16>("server.port").unwrap(), 1234);
    assert_eq!(
        config.source_of("server.port"),
        Some(Some("overrides".to_owned()))
    );

    // A failing reload leaves the previous snapshot in effect and
    // reports a redacted diagnostic (no offending line content).
    files.write(
        "overrides.toml",
        "[server]\ntoken = 'sentinel-secret-token\nport = 1\n",
    );
    let error = config.reload().unwrap_err();
    let text = format!("{error}");
    assert!(!text.contains("sentinel-secret-token"), "leak: {text}");
    assert!(text.contains("overrides"), "layer context: {text}");
    assert_eq!(config.get_at::<u16>("server.port").unwrap(), 1234);
}

#[test]
fn spec19_engine_inherent_get_resolution_pin() {
    // Pins README finding 12: `Config::get` is inherent and returns
    // `ConfigError`, so an extension trait cannot own our uniform
    // `get::<T>` on the engine type (see probe-results.txt section K).
    let config = Config::builder()
        .set_override("n", 42_i64)
        .unwrap()
        .build()
        .unwrap();
    let value: Result<i64, config::ConfigError> = config.get("n");
    assert_eq!(value.unwrap(), 42);
}

#[test]
fn spec19_layers_constant_matches_fixture_order() {
    assert_eq!(
        LAYERS,
        ["defaults", "user", "project", "environment", "overrides"]
    );
}
