//! Commit-order evidence (Stage 06.18 spike, #29; POC-04).
//!
//! These tests pin the CURRENT implemented order (render-after-
//! finalization, #215 / SPEC-15): dispatch runs handler, after hooks
//! and finally hooks to completion before the primary outcome is
//! rendered, secondaries follow on stderr, and the exit status is
//! decided last. They are characterization pins, not a new contract:
//! the SPEC-15 amendment proposal in `docs/specifications/
//! runtime-and-io.md` records whether this order stands.
//!
//! Ordering (commit vs. hooks) is only observable across one shared
//! stream, so the pin suite drives the `tests/fixtures/ordering-probe`
//! child binary with stdout and stderr redirected to the same file:
//! hook/handler markers printed to stdout interleave with the
//! framework's own render in the merged trace.
//!

mod common;
use crate::common::{record, take_calls};

use std::process::ExitCode;

use coconsole::{Application, CommandError, Commands, Hooks, after, command, finally};

#[after]
pub fn after_fail() -> Result<(), CommandError> {
    record("after_fail");
    Err(CommandError::invalid_usage("after failed"))
}

#[finally]
pub fn finally_fail() -> Result<(), CommandError> {
    record("finally_fail");
    Err(CommandError::custom(7, "finally failed")
        .expect("7 is a valid custom code on every platform"))
}

// ---------------------------------------------------------------------------
// Production pins (current behavior, in-process captured path)
// ---------------------------------------------------------------------------

/// Handler succeeds, finally fails: the primary payload still renders
/// (after finalization), the secondary follows on stderr, and the
/// first secondary fixes the exit status (no primary failure).
#[test]
fn pin_handler_success_then_finally_failure() {
    let _serial = crate::common::lock_serial();

    #[command]
    fn greet() -> String {
        record("handler");
        "primary-out".to_string()
    }

    let commands = Commands::compose(|commands| {
        commands.register(greet::COMMAND);
    })
    .unwrap();
    let hooks = Hooks::compose(|hooks| {
        hooks.register(finally_fail::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(hooks)
        .commands(commands)
        .unwrap();

    let outcome = app.try_run_with_args(["tool", "greet"]);

    assert_eq!(outcome.exit_code, ExitCode::from(7));
    assert_eq!(outcome.stdout, "primary-out\n");
    assert_eq!(outcome.stderr, "finally hook failure: finally failed\n");
    assert_eq!(take_calls(), ["handler", "finally_fail"]);
}

/// Handler fails, then finally fails: the primary diagnostic renders
/// first with its own code; the secondary follows without replacing it.
#[test]
fn pin_handler_failure_then_finally_failure() {
    let _serial = crate::common::lock_serial();

    #[command]
    fn greet() -> Result<String, CommandError> {
        record("handler");
        Err(CommandError::general("handler failed"))
    }

    let commands = Commands::compose(|commands| {
        commands.register(greet::COMMAND);
    })
    .unwrap();
    let hooks = Hooks::compose(|hooks| {
        hooks.register(finally_fail::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(hooks)
        .commands(commands)
        .unwrap();

    let outcome = app.try_run_with_args(["tool", "greet"]);

    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert_eq!(
        outcome.stderr,
        "handler failed\nfinally hook failure: finally failed\n"
    );
    assert_eq!(take_calls(), ["handler", "finally_fail"]);
}

/// Finally fails with no primary error and no primary payload
/// (`()` handler): nothing renders for the primary; the secondary is
/// the only diagnostic and fixes the exit status.
#[test]
fn pin_finally_failure_without_primary_error() {
    let _serial = crate::common::lock_serial();

    #[command]
    fn greet() {
        record("handler");
    }

    let commands = Commands::compose(|commands| {
        commands.register(greet::COMMAND);
    })
    .unwrap();
    let hooks = Hooks::compose(|hooks| {
        hooks.register(finally_fail::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(hooks)
        .commands(commands)
        .unwrap();

    let outcome = app.try_run_with_args(["tool", "greet"]);

    assert_eq!(outcome.exit_code, ExitCode::from(7));
    assert_eq!(outcome.stdout, "");
    assert_eq!(outcome.stderr, "finally hook failure: finally failed\n");
    assert_eq!(take_calls(), ["handler", "finally_fail"]);
}

/// After-hook interplay: an after failure is recorded before finally
/// runs, both secondaries report in deterministic order after the
/// primary render, and the FIRST secondary (after) fixes the status.
#[test]
fn pin_after_failure_interplay() {
    let _serial = crate::common::lock_serial();

    #[command]
    fn greet() -> String {
        record("handler");
        "primary-out".to_string()
    }

    let commands = Commands::compose(|commands| {
        commands.register(greet::COMMAND);
    })
    .unwrap();
    let hooks = Hooks::compose(|hooks| {
        hooks.register(after_fail::HOOK);
        hooks.register(finally_fail::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(hooks)
        .commands(commands)
        .unwrap();

    let outcome = app.try_run_with_args(["tool", "greet"]);

    assert_eq!(outcome.exit_code, ExitCode::from(2));
    assert_eq!(outcome.stdout, "primary-out\n");
    assert_eq!(
        outcome.stderr,
        "after hook failure: after failed\nfinally hook failure: finally failed\n"
    );
    assert_eq!(take_calls(), ["handler", "after_fail", "finally_fail"]);
}

// ---------------------------------------------------------------------------
// Merged-stream traces (child probe; ordering made observable)
// ---------------------------------------------------------------------------

#[cfg(unix)]
mod merged_traces {
    use std::{
        fs::OpenOptions,
        io::Read,
        path::PathBuf,
        process::{Command, Stdio},
        sync::OnceLock,
    };

    /// The ordering probe is a downstream fixture crate
    /// (`tests/fixtures/ordering-probe`), built once per test process
    /// into its own `target` directory, like the signal probe.
    fn probe_path() -> PathBuf {
        static BUILT: OnceLock<PathBuf> = OnceLock::new();
        BUILT
            .get_or_init(|| {
                let fixture =
                    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ordering-probe");
                let target_dir = fixture.join("target");
                let mut build = Command::new(env!("CARGO"));
                build
                    .args(["build", "--manifest-path"])
                    .arg(fixture.join("Cargo.toml"))
                    .args(["--target-dir"])
                    .arg(&target_dir);
                let status = build.status().expect("build ordering probe fixture");
                assert!(status.success(), "ordering probe fixture build failed");
                target_dir.join("debug").join("ordering-probe")
            })
            .clone()
    }

    /// Runs one probe mode with stdout and stderr redirected to the
    /// same file, so framework renders and hook/handler markers
    /// interleave in true write order. Returns (merged trace, exit).
    fn run_mode(mode: &str) -> (String, i32) {
        let trace_path = probe_path()
            .parent()
            .unwrap()
            .join(format!("trace-{mode}.log"));
        let file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&trace_path)
            .expect("open merged trace file");
        let stderr_file = file.try_clone().expect("clone trace file handle");
        let status = Command::new(probe_path())
            .env("COCONSOLE_ORDERING_PROBE", mode)
            .stdout(Stdio::from(file))
            .stderr(Stdio::from(stderr_file))
            .status()
            .expect("run ordering probe");
        let mut trace = String::new();
        std::fs::File::open(&trace_path)
            .expect(" reopen trace file")
            .read_to_string(&mut trace)
            .expect("read merged trace");
        (trace, status.code().expect("probe exited via a code"))
    }

    #[test]
    fn merged_trace_handler_success_then_finally_failure() {
        let (trace, exit) = run_mode("handler-ok-finally-fails");
        // The finally marker (hook side-effect output) precedes the
        // framework's primary-out render: commit happens only after
        // finalization completed, even though finalization failed.
        assert_eq!(
            trace,
            "TRACE handler\nTRACE finally\nprimary-out\nfinally hook failure: finally failed\n"
        );
        assert_eq!(exit, 7);
    }

    #[test]
    fn merged_trace_handler_failure_then_finally_failure() {
        let (trace, exit) = run_mode("handler-fails-finally-fails");
        assert_eq!(
            trace,
            "TRACE handler\nTRACE finally\nhandler failed\nfinally hook failure: finally failed\n"
        );
        assert_eq!(exit, 1);
    }

    #[test]
    fn merged_trace_finally_failure_without_primary() {
        let (trace, exit) = run_mode("finally-fails-no-primary");
        assert_eq!(
            trace,
            "TRACE handler\nTRACE finally\nfinally hook failure: finally failed\n"
        );
        assert_eq!(exit, 7);
    }

    #[test]
    fn merged_trace_after_hook_interplay() {
        let (trace, exit) = run_mode("after-interplay");
        assert_eq!(
            trace,
            "TRACE handler\nTRACE after\nTRACE finally\nprimary-out\n\
             after hook failure: after failed\nfinally hook failure: finally failed\n"
        );
        assert_eq!(exit, 2);
    }

    #[test]
    fn merged_trace_explicit_output_commits_during_handler() {
        let (trace, exit) = run_mode("explicit-output");
        // Consumer writes via the handler's own stdout are already
        // irrevocable before finally runs, in every candidate order:
        // deferring the framework render cannot defer explicit
        // output. The returned primary value commits after finally.
        assert_eq!(
            trace,
            "TRACE explicit\nTRACE finally\nprimary-out\nfinally hook failure: finally failed\n"
        );
        assert_eq!(exit, 7);
    }
}

// ---------------------------------------------------------------------------
// Isolated policy model probe (disposable; candidate orders live here only)
// ---------------------------------------------------------------------------
