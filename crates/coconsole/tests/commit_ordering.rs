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
//! The final section is an isolated policy MODEL probe: it replays
//! the SPEC-15 precedence/render rules over scripted scenarios under
//! candidate commit positions. It does not drive production
//! dispatch; candidate orders exist only there. Its deferred policy
//! is cross-checked against the production pins in this file.

use std::{process::ExitCode, sync::Mutex};

use coconsole::{Application, CommandError, Commands, Hooks, after, command, finally};

/// Tests recording through the shared recorder serialize on this lock.
static SERIAL: Mutex<()> = Mutex::new(());

pub static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn record(value: impl Into<String>) {
    CALLS.lock().unwrap().push(value.into());
}

pub fn take_calls() -> Vec<String> {
    core::mem::take(&mut *CALLS.lock().unwrap())
}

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
    let _serial = SERIAL.lock().unwrap();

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
    let _serial = SERIAL.lock().unwrap();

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
    let _serial = SERIAL.lock().unwrap();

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
    let _serial = SERIAL.lock().unwrap();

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

mod policy_model {
    /// Candidate commit positions relative to lifecycle finalization.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Policy {
        /// Current production order (#215): commit after finally.
        DeferredAfterFinally,
        /// Commit immediately after the handler, before after hooks.
        EarlyBeforeAfter,
        /// Commit after after hooks, before finally hooks.
        BetweenAfterAndFinally,
    }

    pub struct Scenario {
        /// Exit code of a primary failure, when the primary failed.
        pub primary_failure: Option<(&'static str, u8)>,
        /// Primary stdout payload for a successful `String` handler.
        pub primary_stdout: &'static str,
        /// `(message, exit code)` for a failing after hook.
        pub after_failure: Option<(&'static str, u8)>,
        /// `(message, exit code)` for a failing finally hook.
        pub finally_failure: Option<(&'static str, u8)>,
        /// The handler writes its own output during execution.
        pub explicit_output: bool,
    }

    pub struct Trace {
        pub events: Vec<String>,
        pub stdout: String,
        pub stderr: String,
        pub exit: u8,
        /// Stdout contents at the moment finally begins: what a
        /// downstream consumer could already have observed (and
        /// acted on) before the finally verdict exists.
        pub stdout_at_finally: String,
    }

    fn commit_primary(
        scenario: &Scenario,
        events: &mut Vec<String>,
        stdout: &mut String,
        stderr: &mut String,
    ) {
        if let Some((message, _)) = &scenario.primary_failure {
            stderr.push_str(message);
            stderr.push('\n');
            events.push(format!("commit:stderr:{message}"));
        } else if !scenario.primary_stdout.is_empty() {
            stdout.push_str(scenario.primary_stdout);
            events.push("commit:stdout:primary-out".to_string());
        } else {
            events.push("commit:none".to_string());
        }
    }

    pub fn run(policy: Policy, scenario: &Scenario) -> Trace {
        let mut events = Vec::new();
        let mut stdout = String::new();
        let mut stderr = String::new();
        let mut secondaries: Vec<(String, u8)> = Vec::new();

        events.push("handler".to_string());
        if scenario.explicit_output {
            // Consumer output bypasses the framework pipeline; it is
            // written when the handler writes, in every policy.
            stdout.push_str("TRACE explicit\n");
            events.push("explicit".to_string());
        }
        if policy == Policy::EarlyBeforeAfter {
            commit_primary(scenario, &mut events, &mut stdout, &mut stderr);
        }

        events.push("after".to_string());
        if let Some((message, code)) = scenario.after_failure {
            secondaries.push((format!("after hook failure: {message}"), code));
        }
        if policy == Policy::BetweenAfterAndFinally {
            commit_primary(scenario, &mut events, &mut stdout, &mut stderr);
        }

        let stdout_at_finally = stdout.clone(); // snapshot at finally entry
        events.push("finally".to_string());
        if let Some((message, code)) = scenario.finally_failure {
            secondaries.push((format!("finally hook failure: {message}"), code));
        }
        if policy == Policy::DeferredAfterFinally {
            commit_primary(scenario, &mut events, &mut stdout, &mut stderr);
        }
        for (line, _) in &secondaries {
            stderr.push_str(line);
            stderr.push('\n');
            events.push(format!("diag:{line}"));
        }
        let exit = match (&scenario.primary_failure, secondaries.first()) {
            (Some((_, code)), _) => *code,
            (None, Some((_, code))) => *code,
            (None, None) => 0,
        };
        events.push(format!("exit:{exit}"));
        Trace {
            events,
            stdout,
            stderr,
            exit,
            stdout_at_finally,
        }
    }

    pub const SUCCESS_THEN_FINALLY_FAILS: Scenario = Scenario {
        primary_failure: None,
        primary_stdout: "primary-out\n",
        after_failure: None,
        finally_failure: Some(("finally failed", 7)),
        explicit_output: false,
    };

    pub const FAILURE_THEN_FINALLY_FAILS: Scenario = Scenario {
        primary_failure: Some(("handler failed", 1)),
        primary_stdout: "",
        after_failure: None,
        finally_failure: Some(("finally failed", 7)),
        explicit_output: false,
    };

    pub const FINALLY_FAILS_NO_PRIMARY: Scenario = Scenario {
        primary_failure: None,
        primary_stdout: "",
        after_failure: None,
        finally_failure: Some(("finally failed", 7)),
        explicit_output: false,
    };

    pub const AFTER_INTERPLAY: Scenario = Scenario {
        primary_failure: None,
        primary_stdout: "primary-out\n",
        after_failure: Some(("after failed", 2)),
        finally_failure: Some(("finally failed", 7)),
        explicit_output: false,
    };

    pub const EXPLICIT_OUTPUT: Scenario = Scenario {
        primary_failure: None,
        primary_stdout: "primary-out\n",
        after_failure: None,
        finally_failure: Some(("finally failed", 7)),
        explicit_output: true,
    };

    pub const ALL: [(&str, &Scenario); 5] = [
        ("handler-ok-finally-fails", &SUCCESS_THEN_FINALLY_FAILS),
        ("handler-fails-finally-fails", &FAILURE_THEN_FINALLY_FAILS),
        ("finally-fails-no-primary", &FINALLY_FAILS_NO_PRIMARY),
        ("after-interplay", &AFTER_INTERPLAY),
        ("explicit-output", &EXPLICIT_OUTPUT),
    ];

    pub const POLICIES: [Policy; 3] = [
        Policy::DeferredAfterFinally,
        Policy::EarlyBeforeAfter,
        Policy::BetweenAfterAndFinally,
    ];
}

use policy_model::{ALL, POLICIES, Policy, run};

/// Cross-check: the model's deferred policy reproduces the
/// production pins above exactly (final triple per case).
#[test]
fn model_deferred_policy_matches_production_pins() {
    for (name, scenario) in ALL {
        if scenario.explicit_output {
            continue; // explicit writes are not in the captured pins
        }
        let trace = run(Policy::DeferredAfterFinally, scenario);
        let expected: (&str, &str, u8) = match name {
            "handler-ok-finally-fails" => {
                ("primary-out\n", "finally hook failure: finally failed\n", 7)
            }
            "handler-fails-finally-fails" => (
                "",
                "handler failed\nfinally hook failure: finally failed\n",
                1,
            ),
            "finally-fails-no-primary" => ("", "finally hook failure: finally failed\n", 7),
            "after-interplay" => (
                "primary-out\n",
                "after hook failure: after failed\nfinally hook failure: finally failed\n",
                2,
            ),
            _ => unreachable!("unknown scenario {name}"),
        };
        assert_eq!(
            (trace.stdout.as_str(), trace.stderr.as_str(), trace.exit),
            expected,
            "scenario {name}"
        );
    }
}

/// Discriminator 1: for every case, the final (stdout, stderr, exit)
/// triple is IDENTICAL under all three candidate orders when the
/// invocation runs to completion. The orders differ only in when
/// bytes become observable, not in what the completed invocation
/// finally shows.
#[test]
fn model_final_triples_are_identical_across_policies() {
    for (name, scenario) in ALL {
        let baseline = run(POLICIES[0], scenario);
        for policy in POLICIES {
            let trace = run(policy, scenario);
            assert_eq!(
                (trace.stdout.as_str(), trace.stderr.as_str(), trace.exit),
                (
                    baseline.stdout.as_str(),
                    baseline.stderr.as_str(),
                    baseline.exit
                ),
                "scenario {name} under {policy:?}"
            );
        }
    }
}

/// Discriminator 2: the commit position relative to the finally
/// event is the only structural difference between the policies.
#[test]
fn model_commit_position_relative_to_finally() {
    let scenario = &policy_model::SUCCESS_THEN_FINALLY_FAILS;
    let deferred = run(Policy::DeferredAfterFinally, scenario);
    let early = run(Policy::EarlyBeforeAfter, scenario);
    let between = run(Policy::BetweenAfterAndFinally, scenario);

    let finally_at = |trace: &policy_model::Trace| {
        trace
            .events
            .iter()
            .position(|event| event == "finally")
            .unwrap()
    };
    let commit_at = |trace: &policy_model::Trace| {
        trace
            .events
            .iter()
            .position(|event| event == "commit:stdout:primary-out")
            .unwrap()
    };

    assert!(commit_at(&deferred) > finally_at(&deferred));
    assert!(commit_at(&early) < finally_at(&early));
    assert!(commit_at(&between) < finally_at(&between));
    // Early also precedes after; Between follows after, precedes finally.
    let after_at = |trace: &policy_model::Trace| {
        trace
            .events
            .iter()
            .position(|event| event == "after")
            .unwrap()
    };
    assert!(commit_at(&early) < after_at(&early));
    assert!(commit_at(&between) > after_at(&between));
}

/// Discriminator 3: irrevocability. At the moment finally runs (and
/// may still fail), early policies have already exposed the success
/// payload on stdout; the deferred policy has exposed nothing yet.
/// A pipeline consumer acting on stdout before process exit would
/// therefore act on a success payload for an invocation that exits
/// 7 under the early orders.
#[test]
fn model_stdout_is_irrevocable_before_finally_under_early_policies() {
    let scenario = &policy_model::SUCCESS_THEN_FINALLY_FAILS;
    assert_eq!(
        run(Policy::DeferredAfterFinally, scenario).stdout_at_finally,
        ""
    );
    assert_eq!(
        run(Policy::EarlyBeforeAfter, scenario).stdout_at_finally,
        "primary-out\n"
    );
    assert_eq!(
        run(Policy::BetweenAfterAndFinally, scenario).stdout_at_finally,
        "primary-out\n"
    );
}

/// Discriminator 4: explicit (consumer) output is written during the
/// handler in EVERY policy and precedes finally unconditionally.
/// Deferring the framework render therefore cannot make the
/// invocation's observable output atomic: under the deferred policy
/// explicit bytes are early while the returned payload is late.
#[test]
fn model_explicit_output_precedes_finally_in_every_policy() {
    let scenario = &policy_model::EXPLICIT_OUTPUT;
    for policy in POLICIES {
        let trace = run(policy, scenario);
        let explicit_at = trace
            .events
            .iter()
            .position(|event| event == "explicit")
            .unwrap();
        let finally_at = trace
            .events
            .iter()
            .position(|event| event == "finally")
            .unwrap();
        assert!(
            explicit_at < finally_at,
            "explicit output must precede finally under {policy:?}"
        );
        // Explicit bytes are always already out; the returned
        // payload joins them before finally only under early orders.
        let expected_at_finally = match policy {
            Policy::DeferredAfterFinally => "TRACE explicit\n",
            Policy::EarlyBeforeAfter | Policy::BetweenAfterAndFinally => {
                "TRACE explicit\nprimary-out\n"
            }
        };
        assert_eq!(trace.stdout_at_finally, expected_at_finally, "{policy:?}");
    }
    // Only the deferred policy also holds the returned payload back.
    let deferred = run(Policy::DeferredAfterFinally, scenario);
    assert_eq!(deferred.stdout, "TRACE explicit\nprimary-out\n");
}
