//! Parity bench: coconsole complex example vs handwritten clap equivalent.
//!
//! Run with `cargo bench -p coconsole-testing --bench parity_clap --locked`.
//! Both sides are the `complex_cli` / `complex_cli_clap` examples
//! included as modules, driven through the same argv surface; the
//! bench asserts identical stdout once before measuring. Stdlib
//! `Instant` harness (repo convention): mean ns/op per scenario in
//! one process on one host — a local comparison signal, not a
//! cross-machine claim. Process-spawn startup, binary size, and
//! incremental rebuild times are measured separately by spawning the
//! example binaries.

#[allow(dead_code, unused_imports)]
#[path = "../examples/complex_cli.rs"]
mod complex_cli;
#[allow(dead_code)]
#[path = "../examples/complex_cli_clap.rs"]
mod complex_cli_clap;

/// The example macros resolve the facade as this crate.
pub use coconsole::__internal;
pub use coconsole::FrozenServices;

use std::hint::black_box;
use std::process::ExitCode;
use std::time::Instant;

use coconsole::__internal::{ParseOutcome, Parser, PublicInput, execute_nested_async};
use coconsole::OutputMode;

const GLOBALS: &[PublicInput<'static>] = &[];

fn measure(label: &str, iterations: u32, mut run: impl FnMut()) {
    run();
    let start = Instant::now();
    for _ in 0..iterations {
        run();
    }
    let elapsed = start.elapsed();
    println!(
        "{label}: {} ns/op over {iterations} iterations",
        elapsed.as_nanos() / u128::from(iterations)
    );
}

/// Minimal current-thread `block_on` (std-only; this crate
/// deliberately does not depend on `coconsole-test-support`).
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::task::{Context, Poll};
    let waker = std::task::Waker::noop();
    let mut cx = Context::from_waker(waker);
    let mut fut = Box::pin(future);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(value) => return value,
            Poll::Pending => std::thread::park(),
        }
    }
}

fn main() {
    let set = complex_cli::command_set().expect("compose");
    let app = complex_cli::build_app().expect("app composes");
    let clap_prebuilt = complex_cli_clap::build_command();
    let coco_prebuilt = Parser::nested("tool", &set, GLOBALS).expect("parser builds");

    let compile_args = [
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

    // Equivalence smoke: identical stdout (and success status) before timing.
    let coco_out = app.try_run_with_args(compile_args);
    let clap_matches = clap_prebuilt
        .clone()
        .try_get_matches_from(compile_args)
        .expect("clap parses");
    let clap_text = complex_cli_clap::dispatch(&clap_matches).expect("clap dispatch");
    assert_eq!(coco_out.stdout, format!("{clap_text}\n"));
    assert_eq!(coco_out.exit_code, ExitCode::SUCCESS);

    measure("compose_app_coco", 2_000, || {
        black_box(complex_cli::build_app().expect("app composes"));
    });
    measure("build_parser_coco_10leaves_no_globals", 2_000, || {
        black_box(Parser::nested("tool", &set, GLOBALS).expect("parser builds"));
    });
    measure("build_command_clap", 2_000, || {
        black_box(complex_cli_clap::build_command());
    });

    measure("parse_only_coco_compile", 10_000, || {
        black_box(coco_prebuilt.parse(compile_args).expect("parse"));
    });
    measure("parse_only_clap_compile", 10_000, || {
        let cmd = clap_prebuilt.clone();
        black_box(cmd.try_get_matches_from(compile_args).expect("parse"));
    });

    measure("e2e_text_coco_compile", 5_000, || {
        black_box(app.try_run_with_args(compile_args));
    });
    measure("e2e_text_clap_compile", 5_000, || {
        let cmd = clap_prebuilt.clone();
        let matches = cmd.try_get_matches_from(compile_args).expect("parse");
        black_box(complex_cli_clap::dispatch(&matches).expect("dispatch"));
    });

    let deep_args = ["tool", "db", "migrate", "up", "--steps", "3"];
    measure("e2e_text_coco_deep_leaf", 5_000, || {
        black_box(app.try_run_with_args(deep_args));
    });
    measure("e2e_text_clap_deep_leaf", 5_000, || {
        let cmd = clap_prebuilt.clone();
        let matches = cmd.try_get_matches_from(deep_args).expect("parse");
        black_box(complex_cli_clap::dispatch(&matches).expect("dispatch"));
    });

    measure("e2e_machine_coco_report", 5_000, || {
        black_box(app.try_run_with_args_and_output_mode(["tool", "report"], OutputMode::Machine));
    });
    measure("parse_plus_manual_json_clap_report", 5_000, || {
        let cmd = clap_prebuilt.clone();
        let matches = cmd.try_get_matches_from(["tool", "report"]).expect("parse");
        let _ = complex_cli_clap::dispatch(&matches).expect("dispatch");
        black_box("{\"commands\":9,\"services\":1}\n".to_string());
    });

    measure("help_coco_root", 2_000, || {
        let out = coco_prebuilt.parse(["tool", "--help"]).expect("help");
        black_box(match out {
            ParseOutcome::Help(text) => text.len(),
            _ => 0,
        });
    });
    measure("help_clap_root", 2_000, || {
        let mut cmd = clap_prebuilt.clone();
        let mut buf: Vec<u8> = Vec::new();
        cmd.write_help(&mut buf).expect("help");
        black_box(buf.len());
    });

    // The prebuilt parser was nested without a version; the version
    // display is measured through the application (cached parser).
    measure("version_coco", 10_000, || {
        let out = app.try_run_with_args(["tool", "--version"]);
        black_box(out.stdout.len());
    });
    measure("version_clap", 10_000, || {
        let cmd = clap_prebuilt.clone();
        let err = cmd
            .try_get_matches_from(["tool", "--version"])
            .expect_err("version display");
        black_box(err.render().to_string().len());
    });

    let bad_args = ["tool", "build", "compile", "--nope", "app"];
    measure("error_coco_unknown_flag", 10_000, || {
        black_box(
            coco_prebuilt
                .parse(bad_args)
                .err()
                .map(|error| error.message().len()),
        );
    });
    measure("error_clap_unknown_flag", 10_000, || {
        let cmd = clap_prebuilt.clone();
        black_box(
            cmd.try_get_matches_from(bad_args)
                .err()
                .map(|error| error.render().to_string().len()),
        );
    });

    // Async leaf (coconsole only; clap has no async dispatch). The
    // free executor path builds its parser per call, so this figure
    // includes parser build on top of parse + async dispatch.
    measure("async_ping_coco_execute_nested_async", 2_000, || {
        let outcome = block_on(execute_nested_async(
            "tool",
            &set,
            GLOBALS,
            None,
            None,
            None,
            ["tool", "ping"],
        ));
        let _ = black_box(outcome);
    });
}
