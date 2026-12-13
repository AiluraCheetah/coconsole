#![cfg(unix)]
//! Build-only sampling profile: where does `Parser::nested` spend
//! its time (validation vs flatten/clones vs clap projection)?
//!
//! Run with `cargo bench -p coconsole-testing --bench profile_build --locked`.
//! Uses `pprof` (perf_event, per-process) over a pure build loop on
//! the complex example tree, writes collapsed stacks to the
//! system temp directory, and prints the top
//! sampled leaf frames by self samples.

#[allow(dead_code, unused_imports)]
#[path = "../examples/complex_cli.rs"]
mod complex_cli;

/// The example macros resolve the facade as this crate.
pub use coconsole::__internal;
pub use coconsole::FrozenServices;

use std::collections::HashMap;
use std::hint::black_box;
use std::time::Instant;

use coconsole::__internal::{Parser, PublicInput};
use pprof::ProfilerGuardBuilder;

const GLOBALS: &[PublicInput<'static>] = &[];

fn main() {
    let set = complex_cli::command_set().expect("compose");
    const ITERATIONS: u32 = 60_000;

    let guard = ProfilerGuardBuilder::default()
        .frequency(9999)
        .build()
        .expect("profiler starts");
    let start = Instant::now();
    for _ in 0..ITERATIONS {
        black_box(Parser::nested("tool", &set, GLOBALS).expect("parser builds"));
    }
    let elapsed = start.elapsed();
    let report = guard.report().build().expect("report builds");

    let path = std::env::temp_dir().join("flamegraph-buildonly.collapsed");
    let mut collapsed = String::new();
    for (frames, count) in &report.data {
        let names: Vec<String> = frames
            .frames
            .iter()
            .rev()
            .filter_map(|inner| inner.first())
            .map(|symbol| symbol.name())
            .collect();
        collapsed.push_str(&names.join(";"));
        collapsed.push_str(&format!(" {count}\n"));
    }
    std::fs::write(&path, collapsed).expect("collapsed stacks write");
    println!("flamegraph[buildonly]: {}", path.display());
    println!(
        "build loop: {} ns/op over {ITERATIONS} iterations",
        elapsed.as_nanos() / u128::from(ITERATIONS)
    );

    let mut self_counts: HashMap<String, isize> = HashMap::new();
    let mut total: isize = 0;
    for (frames, count) in &report.data {
        total += *count;
        if let Some(leaf) = frames.frames.first().and_then(|inner| inner.first()) {
            *self_counts.entry(leaf.name().to_string()).or_insert(0) += *count;
        }
    }
    let mut top: Vec<_> = self_counts.into_iter().collect();
    top.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    println!("== build-only top self frames (total samples: {total}) ==");
    for (name, n) in top.into_iter().take(20) {
        println!("{n:6}  {name}");
    }
}
