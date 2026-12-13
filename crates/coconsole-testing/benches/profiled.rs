#![cfg(unix)]
//! Sampling profile of the parity workloads (both sides).
//!
//! Run with `cargo bench -p coconsole-testing --bench profiled --locked`.
//! Uses `pprof` (perf_event, per-process; no `perf` binary needed)
//! at 999 Hz while each side runs its hot loops, then writes
//! collapsed stacks per side in the system temp directory and prints the
//! top sampled leaf frames. Included example modules are the same
//! `complex_cli` / `complex_cli_clap` pair as `parity_clap.rs`.

#[allow(dead_code, unused_imports)]
#[path = "../examples/complex_cli.rs"]
mod complex_cli;
#[allow(dead_code, unused_imports)]
#[path = "../examples/complex_cli_clap.rs"]
mod complex_cli_clap;

/// The example macros resolve the facade as this crate.
pub use coconsole::__internal;
pub use coconsole::FrozenServices;

use std::collections::HashMap;
use std::hint::black_box;

use coconsole::__internal::{Parser, PublicInput};
use pprof::ProfilerGuardBuilder;

const GLOBALS: &[PublicInput<'static>] = &[];
const COMPILE_ARGS: [&str; 11] = [
    "tool",
    "build",
    "compile",
    "--release",
    "-j",
    "8",
    "--features",
    "a",
    "--features",
    "b",
    "app",
];

/// Writes the sampled stacks in collapsed-stack format
/// (`frame;frame;… count`, root first) for external flamegraph
/// renderers. This replaces pprof's inferno SVG writer, whose
/// quick-xml dependency carries open advisories.
fn write_collapsed(report: &pprof::Report, path: &std::path::Path) {
    let mut out = String::new();
    for (frames, count) in &report.data {
        let names: Vec<String> = frames
            .frames
            .iter()
            .rev()
            .filter_map(|inner| inner.first())
            .map(|symbol| symbol.name())
            .collect();
        out.push_str(&names.join(";"));
        out.push_str(&format!(" {count}\n"));
    }
    std::fs::write(path, out).expect("collapsed stacks write");
}

fn profile(label: &str, workload: impl FnMut()) {
    let guard = ProfilerGuardBuilder::default()
        .frequency(999)
        .build()
        .expect("profiler starts");
    let mut workload = workload;
    workload();
    let report = guard.report().build().expect("report builds");
    let path = std::env::temp_dir().join(format!("flamegraph-{label}.collapsed"));
    write_collapsed(&report, &path);
    println!("flamegraph[{label}]: {}", path.display());

    // Self time: innermost frame of each stack (first in pprof order),
    // weighted by the stack's sample count.
    let mut self_counts: HashMap<String, isize> = HashMap::new();
    let mut root_counts: HashMap<String, isize> = HashMap::new();
    for (frames, count) in &report.data {
        if let Some(leaf) = frames.frames.first().and_then(|inner| inner.first()) {
            *self_counts.entry(leaf.name().to_string()).or_insert(0) += *count;
        }
        if let Some(root) = frames.frames.last().and_then(|inner| inner.first()) {
            *root_counts.entry(root.name().to_string()).or_insert(0) += *count;
        }
    }
    let mut top: Vec<_> = self_counts.into_iter().collect();
    top.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    println!("== {label} top self frames ==");
    for (name, n) in top.into_iter().take(14) {
        println!("{n:6}  {name}");
    }
    let mut roots: Vec<_> = root_counts.into_iter().collect();
    roots.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    println!("== {label} outermost frame (sanity: expect main/run) ==");
    for (name, n) in roots.into_iter().take(3) {
        println!("{n:6}  {name}");
    }
}

fn main() {
    let set = complex_cli::command_set().expect("compose");
    let app = complex_cli::build_app().expect("app composes");
    let mut coco_prebuilt = Parser::nested("tool", &set, GLOBALS).expect("parser builds");
    let clap_prebuilt = complex_cli_clap::build_command();

    profile("coco", || {
        for _ in 0..3_000 {
            black_box(Parser::nested("tool", &set, GLOBALS).expect("build"));
        }
        for _ in 0..100_000 {
            black_box(coco_prebuilt.parse_mut(COMPILE_ARGS).expect("parse"));
        }
        for _ in 0..20_000 {
            black_box(app.try_run_with_args(COMPILE_ARGS));
        }
        for _ in 0..3_000 {
            black_box(coco_prebuilt.parse(["tool", "--help"]).expect("help"));
        }
    });

    profile("clap", || {
        for _ in 0..10_000 {
            black_box(complex_cli_clap::build_command());
        }
        for _ in 0..100_000 {
            let cmd = clap_prebuilt.clone();
            black_box(cmd.try_get_matches_from(COMPILE_ARGS).expect("parse"));
        }
        for _ in 0..3_000 {
            let mut cmd = clap_prebuilt.clone();
            let mut buf: Vec<u8> = Vec::new();
            cmd.write_help(&mut buf).expect("help");
            black_box(buf.len());
        }
    });
}
