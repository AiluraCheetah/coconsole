//! Benchmark binary for the 07.01 phase-2 real-file fixtures.
//!
//! Usage: `bench <mode> <iterations> [--rss]` with the five layer files
//! in the directory named by `COCO_BENCH_DIR`. Modes:
//! - `lightweight`: own TOML recursive merger (adapted from 01-11).
//! - `config-stamped`: config-rs behind the stamped-source wrapper.
//! - `config-builtin`: config-rs built-in file sources.
//!
//! Feature gates exist so `benchmark.py` can build per-engine binaries
//! for the stripped-size row.
#[cfg(any(feature = "bench-lightweight", feature = "bench-config"))]
use serde::Deserialize;
#[cfg(any(feature = "bench-lightweight", feature = "bench-config"))]
use std::hint::black_box;
#[cfg(any(feature = "bench-lightweight", feature = "bench-config"))]
use std::path::PathBuf;

#[cfg(any(feature = "bench-lightweight", feature = "bench-config"))]
#[derive(Debug, Deserialize, PartialEq)]
struct BenchConfig {
    server: Server,
    tags: Vec<String>,
    limits: Limits,
    items: Vec<Item>,
}

#[cfg(any(feature = "bench-lightweight", feature = "bench-config"))]
#[derive(Debug, Deserialize, PartialEq)]
struct Server {
    host: String,
    port: u16,
    workers: u32,
    token: String,
}

#[cfg(any(feature = "bench-lightweight", feature = "bench-config"))]
#[derive(Debug, Deserialize, PartialEq)]
struct Limits {
    rate: u32,
    burst: u32,
}

#[cfg(any(feature = "bench-lightweight", feature = "bench-config"))]
#[derive(Debug, Deserialize, PartialEq)]
struct Item {
    name: String,
    weight: u32,
}

#[cfg(any(feature = "bench-lightweight", feature = "bench-config"))]
fn layer_paths() -> Vec<PathBuf> {
    let dir = std::env::var("COCO_BENCH_DIR").expect("COCO_BENCH_DIR set");
    ["defaults", "user", "project", "environment", "overrides"]
        .iter()
        .map(|name| PathBuf::from(&dir).join(format!("{name}.toml")))
        .collect()
}

#[cfg(feature = "bench-lightweight")]
fn lightweight_load() -> BenchConfig {
    fn merge(target: &mut toml::Table, incoming: toml::Table) {
        for (name, value) in incoming {
            match value {
                toml::Value::Table(table) => {
                    if !matches!(target.get(&name), Some(toml::Value::Table(_))) {
                        target.insert(name.clone(), toml::Value::Table(toml::Table::new()));
                    }
                    merge(
                        target.get_mut(&name).unwrap().as_table_mut().unwrap(),
                        table,
                    );
                }
                scalar_or_array => {
                    target.insert(name, scalar_or_array);
                }
            }
        }
    }
    let mut result = toml::Table::new();
    for path in layer_paths() {
        let text = std::fs::read_to_string(&path).unwrap();
        let table: toml::Table = text.parse().unwrap();
        merge(&mut result, table);
    }
    toml::Value::Table(result).try_into().unwrap()
}

#[cfg(feature = "bench-config")]
fn stamped_load() -> BenchConfig {
    let config =
        coconsole_poc_config_provenance::stamped_config_from_files(&layer_paths()).unwrap();
    config.get().unwrap()
}

#[cfg(feature = "bench-config")]
fn builtin_load() -> BenchConfig {
    let config = coconsole_poc_config_provenance::file_config_from_paths(&layer_paths()).unwrap();
    config.get().unwrap()
}

#[cfg(not(any(feature = "bench-lightweight", feature = "bench-config")))]
fn main() {
    eprintln!("build bench with --features bench-lightweight or bench-config");
    std::process::exit(2);
}

#[cfg(any(feature = "bench-lightweight", feature = "bench-config"))]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("lightweight");
    let iterations: usize = args
        .get(2)
        .map_or(1, |s| s.parse().expect("iterations is a number"));
    for _ in 0..iterations {
        let loaded = match mode {
            #[cfg(feature = "bench-lightweight")]
            "lightweight" => lightweight_load(),
            #[cfg(feature = "bench-config")]
            "config-stamped" => stamped_load(),
            #[cfg(feature = "bench-config")]
            "config-builtin" => builtin_load(),
            _ => panic!("mode {mode} is not compiled into this binary"),
        };
        black_box(loaded);
    }
    println!("iterations={iterations}");
    if args.get(3).map(String::as_str) == Some("--rss") {
        let status = std::fs::read_to_string("/proc/self/status").expect("Linux procfs RSS");
        let peak = status
            .lines()
            .find_map(|line| line.strip_prefix("VmHWM:"))
            .and_then(|row| row.split_whitespace().next())
            .expect("kernel reports VmHWM");
        println!("peak_kib={peak}");
    }
}
