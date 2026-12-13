//! Probe printer: builds each candidate construction and prints the origin
//! observed at every path of the public `Config.cache` tree. Values are
//! never printed; kinds and origins only.
use coconsole_poc_config_provenance::{
    LAYERS, StampedSource, TypedFixture, TypedServer, leaf_kinds, origins_of,
    snapshot_diff_origins, stamped_config, stamped_layer, toml_layers,
};
use config::{Config, Environment, File, FileFormat, Map, Value, ValueKind};
use std::collections::BTreeMap;

fn show(title: &str, config: &Config) {
    println!("== {title}");
    for (path, origin) in origins_of(config) {
        println!("  {path} <- {origin:?}");
    }
    let mut leaves = BTreeMap::new();
    leaf_kinds(&config.cache, "", &mut leaves);
    for (path, kind) in leaves {
        // The fixture token is a sentinel, but the probe still never
        // prints a secret-classified value.
        let kind = if path.ends_with(".token") {
            "String(\"[REDACTED]\")".to_owned()
        } else {
            kind
        };
        println!("  kind {path} = {kind}");
    }
}

#[allow(unsafe_code)] // probe binary sets its own env vars
fn main() {
    let env = BTreeMap::from([
        ("COCO_HOST".to_owned(), "env.example".to_owned()),
        ("COCO_TOKEN".to_owned(), "env-secret".to_owned()),
    ]);

    // A. Stamped Map layers (wrapper candidate 1).
    let stamped = stamped_config(&env, Some(9000)).expect("stamped build");
    show("A stamped Map layers", &stamped.snapshot());
    println!(
        "  typed port = {:?}",
        stamped.get_at::<i64>("server.port").ok()
    );

    // B. Built-in sources: set_default + File::from_str + set_override.
    let documents = toml_layers(&env, None);
    let mut builder = Config::builder();
    for (key, value) in [
        ("server.host", config::Value::from("127.0.0.1")),
        ("server.port", config::Value::from(8000_i64)),
        ("server.workers", config::Value::from(1_i64)),
        ("server.token", config::Value::from("fixture")),
    ] {
        builder = builder.set_default(key, value).expect("set_default");
    }
    let builtin = builder
        .set_default("tags", vec![config::Value::from("default")])
        .expect("set_default tags")
        .add_source(File::from_str(&documents[1], FileFormat::Toml))
        .add_source(File::from_str(&documents[2], FileFormat::Toml))
        .set_override("server.port", 9000_i64)
        .expect("set_override")
        .build()
        .expect("builtin build");
    show("B built-in sources (no environment layer)", &builtin);

    // C. Built-in Environment source, process env set by this binary only.
    // SAFETY: this probe binary is single-threaded here; no other thread
    // reads the process environment concurrently.
    unsafe {
        std::env::set_var("COCO_SPK_SERVER__HOST", "env.example");
        std::env::set_var("COCO_SPK_SERVER__PORT", "9000");
    }
    let env_config = Config::builder()
        .add_source(
            Environment::with_prefix("COCO_SPK")
                .prefix_separator("_")
                .separator("__")
                .try_parsing(true),
        )
        .build()
        .expect("environment build");
    show("C built-in Environment source", &env_config);

    // C2. Empty value: present or ignored by the built-in source?
    // SAFETY: same single-threaded probe-binary argument as above.
    unsafe {
        std::env::set_var("COCO_SPK_SERVER__HOST", "");
    }
    let env_empty = Config::builder()
        .add_source(
            Environment::with_prefix("COCO_SPK")
                .prefix_separator("_")
                .separator("__")
                .try_parsing(true),
        )
        .build()
        .expect("environment build");
    show("C2 built-in Environment, empty host", &env_empty);

    // D. Config::try_from control (synthetic construction).
    let typed = TypedFixture {
        server: TypedServer {
            host: "typed.example".to_owned(),
            port: 1234,
        },
    };
    let try_from = Config::try_from(&typed).expect("try_from");
    show("D Config::try_from control", &try_from);

    // E. Snapshot-diff origins (fallback candidate) on the 01-11 fixture.
    println!("== E snapshot-diff origins");
    match snapshot_diff_origins(&env, Some(9000)) {
        Ok(origins) => {
            for (path, layer) in origins {
                println!("  {path} <- {layer}");
            }
        }
        Err(e) => println!("  error: {e}"),
    }
    // E2. Equal-value override control: override repeats project's port.
    println!("== E2 snapshot-diff, override repeats project value (port=8100)");
    match snapshot_diff_origins(&env, Some(8100)) {
        Ok(origins) => {
            for (path, layer) in origins {
                println!("  {path} <- {layer}");
            }
        }
        Err(e) => println!("  error: {e}"),
    }
    let stamped_equal = stamped_config(&env, Some(8100)).expect("stamped build");
    println!(
        "  stamped server.port <- {:?}",
        origins_of(&stamped_equal.snapshot())["server.port"]
    );

    // F. Type replacement: scalar replaces table, then table over scalar.
    let mut builder = Config::builder();
    builder = builder.add_source(StampedSource::new(
        stamped_layer("[server]\nhost='h'\nport=1\n", "defaults").expect("layer"),
    ));
    builder = builder.add_source(StampedSource::new(
        stamped_layer("server='scalar'\n", "user").expect("layer"),
    ));
    show("F1 scalar replaces table", &builder.build().expect("build"));
    let mut builder = Config::builder();
    builder = builder.add_source(StampedSource::new(
        stamped_layer("server='scalar'\n", "defaults").expect("layer"),
    ));
    builder = builder.add_source(StampedSource::new(
        stamped_layer("[server]\nhost='h'\n", "user").expect("layer"),
    ));
    show("F2 table replaces scalar", &builder.build().expect("build"));

    // G. Dotted flat keys and key case through a Map source.
    let flat: Map<String, Value> = Map::from([(
        "Server.Host".to_owned(),
        Value::new(
            Some(&"defaults".to_owned()),
            ValueKind::String("flat.example".into()),
        ),
    )]);
    let dotted = Config::builder()
        .add_source(StampedSource::new(flat))
        .build()
        .expect("build");
    show("G flat dotted/cased Map key", &dotted);
    println!(
        "  get server.host = {:?}",
        dotted.get_string("server.host").ok()
    );
    println!(
        "  get Server.Host = {:?}",
        dotted.get_string("Server.Host").ok()
    );

    // H. TOML datetime through the built-in File source, and through our
    // stamped conversion.
    let from_file = Config::builder()
        .add_source(File::from_str(
            "when=2026-01-01T00:00:00Z\nn=1\n",
            FileFormat::Toml,
        ))
        .build()
        .expect("build");
    show("H1 datetime via File source", &from_file);
    let mut builder = Config::builder();
    builder = builder.add_source(StampedSource::new(
        stamped_layer("when=2026-01-01T00:00:00Z\nn=1\n", "defaults").expect("layer"),
    ));
    show(
        "H2 datetime via stamped conversion",
        &builder.build().expect("build"),
    );

    // I. Real file through File::with_name: what uri becomes the origin?
    let dir = std::env::temp_dir().join("coconsole-spike-07-01");
    std::fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join("user.toml");
    std::fs::write(&file, "[server]\nhost='file.example'\n").expect("temp file");
    let stem = file.with_extension("");
    let from_name = Config::builder()
        .add_source(File::with_name(stem.to_str().expect("utf-8 path")).format(FileFormat::Toml))
        .build()
        .expect("build");
    show("I File::with_name real file", &from_name);
    let _ = std::fs::remove_dir_all(&dir);

    // J. Layers list sanity for the fixture shared with 01-11.
    println!("== J layers: {LAYERS:?}");
}
