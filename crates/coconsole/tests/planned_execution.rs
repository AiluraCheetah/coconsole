//! Planned execution (#224, Stage 05.21): a handler prepares an
//! immutable plan, the runtime authorizes it under its dry-run /
//! confirmation / force policy, and then simulates or applies it.
//! Handlers never decide that policy: they declare `--dry-run`,
//! `--yes` and `--force` as ordinary flag inputs, build the
//! [`Authorization`], and hand prepare/simulate/apply closures to
//! the runtime pipeline. Simulation runs prepare and simulate only —
//! never apply — so it returns the packaged outcome with no domain
//! side effects; a protection error blocks apply even under force;
//! an unconfirmed, non-interactive invocation fails closed.

use std::sync::Mutex;

use coconsole::{
    Application, Authorization, CommandError, Plan, PlannedOutcome, command, run_planned,
};

/// Tests recording through the shared recorder serialize on this
/// lock so parallel test threads cannot interleave their records.
static SERIAL: Mutex<()> = Mutex::new(());

pub static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn record(value: impl Into<String>) {
    CALLS.lock().unwrap().push(value.into());
}

pub fn take_calls() -> Vec<String> {
    core::mem::take(&mut *CALLS.lock().unwrap())
}

/// One prepared plan for the composed-application cases: applying it
/// changes the target, so it requires confirmation, and the
/// `protected` target is under a hard protection error.
struct SyncPlan {
    target: String,
    protected: bool,
}

impl Plan for SyncPlan {
    fn requires_confirmation(&self) -> bool {
        true
    }

    fn protection_error(&self) -> Option<CommandError> {
        self.protected
            .then(|| CommandError::general("target is protected"))
    }
}

#[command]
fn sync_project(
    #[arg] target: String,
    #[flag] dry_run: bool,
    #[flag] yes: bool,
    #[flag] force: bool,
) -> Result<String, CommandError> {
    let authorization = Authorization::new(dry_run, yes, force, false);
    let protected = target == "protected";
    let outcome = run_planned(
        authorization,
        || {
            record("prepare");
            Ok(SyncPlan {
                target: target.clone(),
                protected,
            })
        },
        |plan| {
            record("simulate");
            Ok(format!("would-sync:{}", plan.target))
        },
        |plan, auth| {
            record("apply");
            Ok(format!("synced:{}:force={}", plan.target, auth.force()))
        },
        None,
    )?;
    Ok(match outcome {
        PlannedOutcome::Simulated(text) => format!("simulated:{text}"),
        PlannedOutcome::Applied(text) => format!("applied:{text}"),
    })
}

fn app() -> coconsole::CommandApplication {
    let commands = coconsole::Commands::compose(|commands| {
        commands.register(sync_project::COMMAND);
    })
    .unwrap();
    Application::new("tool").commands(commands).unwrap()
}

#[test]
fn dry_run_simulates_without_applying() {
    let _serial = SERIAL.lock().unwrap();
    let outcome = app().try_run_with_args(["tool", "sync-project", "alpha", "--dry-run"]);

    assert_eq!(outcome.exit_code, std::process::ExitCode::from(0));
    assert_eq!(outcome.stdout, "simulated:would-sync:alpha\n");
    assert_eq!(take_calls(), ["prepare", "simulate"]);
}

#[test]
fn confirmed_apply_runs_apply_once_and_receives_force() {
    let _serial = SERIAL.lock().unwrap();
    let outcome = app().try_run_with_args(["tool", "sync-project", "alpha", "--yes", "--force"]);

    assert_eq!(outcome.exit_code, std::process::ExitCode::from(0));
    assert_eq!(outcome.stdout, "applied:synced:alpha:force=true\n");
    assert_eq!(take_calls(), ["prepare", "apply"]);
}

#[test]
fn unconfirmed_non_interactive_fails_closed_before_apply() {
    let _serial = SERIAL.lock().unwrap();
    let outcome = app().try_run_with_args(["tool", "sync-project", "alpha"]);

    assert_eq!(outcome.exit_code, std::process::ExitCode::from(1));
    assert!(outcome.stdout.is_empty(), "stdout: {}", outcome.stdout);
    assert!(
        outcome.stderr.contains("confirmation required"),
        "stderr: {}",
        outcome.stderr
    );
    assert_eq!(take_calls(), ["prepare"]);
}

#[test]
fn protection_blocks_apply_even_under_force() {
    let _serial = SERIAL.lock().unwrap();
    let outcome =
        app().try_run_with_args(["tool", "sync-project", "protected", "--yes", "--force"]);

    assert_eq!(outcome.exit_code, std::process::ExitCode::from(1));
    assert!(
        outcome.stderr.contains("target is protected"),
        "stderr: {}",
        outcome.stderr
    );
    assert_eq!(take_calls(), ["prepare"]);
}

#[test]
fn dry_run_simulates_even_a_protected_plan() {
    let _serial = SERIAL.lock().unwrap();
    let outcome = app().try_run_with_args(["tool", "sync-project", "protected", "--dry-run"]);

    assert_eq!(outcome.exit_code, std::process::ExitCode::from(0));
    assert_eq!(outcome.stdout, "simulated:would-sync:protected\n");
    assert_eq!(take_calls(), ["prepare", "simulate"]);
}
