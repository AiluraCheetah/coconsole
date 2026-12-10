//! Integrated invocation lifecycle (#215, Stage 05.19): one composed
//! application — composition, frozen DI, hooks, cancellation and
//! shutdown — driven through the supported entry points to its final
//! outcome: rendered output and process status. The pieces are
//! pinned separately by their own suites (#198–#214); this suite pins
//! them composed, through the public captured path
//! (`try_run_with_args`) and, for the caller-polled async path, the
//! composed root executor. Every entry point completes full dispatch
//! (finally hooks included) before any output is rendered; the
//! primary outcome renders first, secondary after/finally failures
//! follow on stderr in deterministic order, and the status
//! precedence of #209 applies. The commit-order question against
//! Stage 06.18 remains POC-04-gated (SPEC-15).

use std::{
    future::Future,
    process::ExitCode,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

use coconsole::__internal::{SyncOutcome, execute_root_async};
use coconsole::{
    Application, CancellationToken, CommandError, Commands, FrozenServices, HookSet, Hooks,
    Services, after, before, command, finally,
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

mod declarations {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use coconsole::service;

    pub static CONFIG_BUILDS: AtomicUsize = AtomicUsize::new(0);

    pub struct Config(pub u32);

    #[service]
    pub fn config() -> Config {
        CONFIG_BUILDS.fetch_add(1, Ordering::SeqCst);
        Config(7)
    }
}

fn frozen_config() -> FrozenServices {
    let mut services = Services::new();
    services.register(declarations::config::SERVICE).unwrap();
    services.freeze()
}

fn config_builds() -> usize {
    declarations::CONFIG_BUILDS.load(Ordering::SeqCst)
}

#[before]
pub fn before_a() -> Result<(), CommandError> {
    record("before_a");
    Ok(())
}

#[before]
pub fn before_b() -> Result<(), CommandError> {
    record("before_b");
    Ok(())
}

#[before]
pub fn before_fail() -> Result<(), CommandError> {
    record("before_fail");
    Err(CommandError::general("before hook failed"))
}

#[before]
pub fn before_cancelling(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
    record("before_cancel");
    token.cancel();
    Ok(())
}

#[after]
pub fn after_a() -> Result<(), CommandError> {
    record("after_a");
    Ok(())
}

#[after]
pub fn after_b() -> Result<(), CommandError> {
    record("after_b");
    Ok(())
}

#[after]
pub fn after_fail() -> Result<(), CommandError> {
    record("after_fail");
    Err(CommandError::invalid_usage("after hook failed"))
}

#[finally]
pub fn finally_a(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
    record(format!("finally_a:{}", token.is_cancelled()));
    Ok(())
}

#[finally]
pub fn finally_b(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
    record(format!("finally_b:{}", token.is_cancelled()));
    Ok(())
}

#[finally]
pub fn finally_fail() -> Result<(), CommandError> {
    record("finally_fail");
    Err(CommandError::general("finally hook failed"))
}

fn ok_hooks() -> HookSet {
    Hooks::compose(|hooks| {
        hooks.register(before_a::HOOK);
        hooks.register(before_b::HOOK);
        hooks.register(after_a::HOOK);
        hooks.register(after_b::HOOK);
        hooks.register(finally_a::HOOK);
        hooks.register(finally_b::HOOK);
    })
    .unwrap()
}

/// Integrated success: DI resolves for the selected leaf, before
/// hooks run in registration order, after/finally in reverse, and
/// the captured outcome carries the handler output at SUCCESS.
#[test]
fn composed_success_runs_the_full_lifecycle_in_order() {
    let _serial = SERIAL.lock().unwrap();

    #[command]
    fn greet(#[arg] name: String, config: declarations::Config) -> String {
        record("handler");
        format!("ran:{name}:{}", config.0)
    }

    let commands = Commands::compose(|commands| {
        commands.register(greet::COMMAND);
    })
    .unwrap();
    let app = Application::new("tool")
        .services(frozen_config())
        .hooks(ok_hooks())
        .commands(commands)
        .unwrap();

    let builds_before = config_builds();
    let outcome = app.try_run_with_args(["tool", "greet", "ada"]);

    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "ran:ada:7\n");
    assert_eq!(outcome.stderr, "");
    assert_eq!(config_builds() - builds_before, 1);
    assert_eq!(
        take_calls(),
        [
            "before_a",
            "before_b",
            "handler",
            "after_b",
            "after_a",
            "finally_b:false",
            "finally_a:false",
        ]
    );
}

/// Parse failure is primary before dispatch exists: no hooks, no
/// handler, no service construction, usage status.
#[test]
fn parse_failure_constructs_nothing_and_runs_no_hooks() {
    let _serial = SERIAL.lock().unwrap();

    #[command]
    fn greet(#[arg] name: String, config: declarations::Config) -> String {
        record("handler");
        format!("ran:{name}:{}", config.0)
    }

    let commands = Commands::compose(|commands| {
        commands.register(greet::COMMAND);
    })
    .unwrap();
    let app = Application::new("tool")
        .services(frozen_config())
        .hooks(ok_hooks())
        .commands(commands)
        .unwrap();

    let builds_before = config_builds();
    let outcome = app.try_run_with_args(["tool", "greet"]);

    assert_eq!(outcome.exit_code, ExitCode::from(2));
    assert_eq!(outcome.stdout, "");
    assert!(
        outcome
            .stderr
            .contains("the following required arguments were not provided"),
        "parse diagnostic missing: {:?}",
        outcome.stderr
    );
    assert_eq!(config_builds() - builds_before, 0);
    assert_eq!(take_calls(), Vec::<String>::new());
}

/// Help and version are fast paths on a composed application: display
/// text only, no hooks, no service construction.
#[test]
fn help_and_version_construct_nothing() {
    let _serial = SERIAL.lock().unwrap();

    #[command]
    fn greet(#[arg] name: String, config: declarations::Config) -> String {
        record("handler");
        format!("ran:{name}:{}", config.0)
    }

    let hooks = Hooks::compose(|hooks| {
        hooks.register(finally_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .version("2.0")
        .services(frozen_config())
        .hooks(hooks)
        .root(greet::COMMAND)
        .unwrap();

    let builds_before = config_builds();
    let help = app.try_run_with_args(["tool", "--help"]);
    assert_eq!(help.exit_code, ExitCode::SUCCESS);
    assert!(
        help.stdout.contains("Usage: tool"),
        "help text missing: {:?}",
        help.stdout
    );

    let version = app.try_run_with_args(["tool", "--version"]);
    assert_eq!(version.exit_code, ExitCode::SUCCESS);
    assert_eq!(version.stdout, "tool 2.0\n");

    assert_eq!(config_builds() - builds_before, 0);
    assert_eq!(take_calls(), Vec::<String>::new());
}

/// A failing before hook is the primary outcome: later before hooks
/// and the handler never run, after hooks do not run (no handler
/// outcome exists), finally hooks still finalize.
#[test]
fn before_hook_failure_is_primary_and_finalizes() {
    let _serial = SERIAL.lock().unwrap();

    #[command]
    fn greet(#[arg] name: String) -> String {
        record("handler");
        format!("ran:{name}")
    }

    let commands = Commands::compose(|commands| {
        commands.register(greet::COMMAND);
    })
    .unwrap();
    let hooks = Hooks::compose(|hooks| {
        hooks.register(before_a::HOOK);
        hooks.register(before_fail::HOOK);
        hooks.register(before_b::HOOK);
        hooks.register(after_a::HOOK);
        hooks.register(finally_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(hooks)
        .commands(commands)
        .unwrap();

    let outcome = app.try_run_with_args(["tool", "greet", "ada"]);

    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert_eq!(outcome.stderr, "before hook failed\n");
    assert_eq!(take_calls(), ["before_a", "before_fail", "finally_a:false"]);
}

/// Handler failure stays primary: after and finally failures are
/// reported after it, in deterministic order, without replacing its
/// status.
#[test]
fn handler_failure_keeps_primary_and_reports_secondaries_in_order() {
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
        hooks.register(after_fail::HOOK);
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
        "handler failed\nafter hook failure: after hook failed\nfinally hook failure: finally hook failed\n"
    );
    assert_eq!(take_calls(), ["handler", "after_fail", "finally_fail"]);
}

/// With no primary failure, the first secondary failure in
/// deterministic order fixes the process status; the successful
/// primary output still stands.
#[test]
fn secondary_failure_fixes_status_when_primary_succeeds() {
    let _serial = SERIAL.lock().unwrap();

    #[command]
    fn greet() -> String {
        record("handler");
        "done".to_string()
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
    assert_eq!(outcome.stdout, "done\n");
    assert_eq!(
        outcome.stderr,
        "after hook failure: after hook failed\nfinally hook failure: finally hook failed\n"
    );
    assert_eq!(take_calls(), ["handler", "after_fail", "finally_fail"]);
}

/// Cancellation requested by a before hook skips the handler
/// exactly like an entry cancellation: primary `invocation
/// cancelled`, finally hooks observe the cancelled token.
#[test]
fn cancellation_before_the_handler_skips_it_and_finalizes() {
    let _serial = SERIAL.lock().unwrap();

    #[command]
    fn greet() -> String {
        record("handler");
        "ran".to_string()
    }

    let commands = Commands::compose(|commands| {
        commands.register(greet::COMMAND);
    })
    .unwrap();
    let hooks = Hooks::compose(|hooks| {
        hooks.register(before_cancelling::HOOK);
        hooks.register(after_a::HOOK);
        hooks.register(finally_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(hooks)
        .commands(commands)
        .unwrap();

    let outcome = app.try_run_with_args(["tool", "greet"]);

    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert_eq!(outcome.stderr, "invocation cancelled\n");
    assert_eq!(take_calls(), ["before_cancel", "finally_a:true"]);
}

/// Shutdown mid-handler through the composed application: the
/// request reaches the handler through its token, RAII guard drops
/// as the handler frame exits, after and finally hooks finalize,
/// and the handler's own error stays primary.
#[test]
fn shutdown_during_the_handler_finalizes_in_order() {
    let _serial = SERIAL.lock().unwrap();
    static CAPTURED: Mutex<Option<CancellationToken>> = Mutex::new(None);
    static STARTED: AtomicBool = AtomicBool::new(false);

    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            record("guard-dropped");
        }
    }

    #[command]
    fn work(
        config: declarations::Config,
        #[cancellation] token: CancellationToken,
    ) -> Result<String, CommandError> {
        let _guard = Guard;
        record(format!("start:{}:{}", token.is_cancelled(), config.0));
        CAPTURED.lock().unwrap().replace(token.clone());
        STARTED.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !token.is_cancelled() {
            assert!(
                Instant::now() < deadline,
                "handler never observed the shutdown request"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        record("observed-cancel");
        Err(CommandError::general("stopped on shutdown"))
    }

    let commands = Commands::compose(|commands| {
        commands.register(work::COMMAND);
    })
    .unwrap();
    let hooks = Hooks::compose(|hooks| {
        hooks.register(before_a::HOOK);
        hooks.register(after_a::HOOK);
        hooks.register(finally_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .services(frozen_config())
        .hooks(hooks)
        .commands(commands)
        .unwrap();
    take_calls();

    let (success, stdout, stderr) = std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let outcome = app.try_run_with_args(["tool", "work"]);
            (
                outcome.exit_code == ExitCode::SUCCESS,
                outcome.stdout,
                outcome.stderr,
            )
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while !STARTED.load(Ordering::SeqCst) {
            assert!(Instant::now() < deadline, "handler never started");
            std::thread::sleep(Duration::from_millis(1));
        }
        CAPTURED
            .lock()
            .unwrap()
            .clone()
            .expect("handler published its token before starting work")
            .cancel();
        worker.join().expect("invocation thread panicked")
    });

    assert!(!success);
    assert_eq!(stdout, "");
    assert_eq!(stderr, "stopped on shutdown\n");
    assert_eq!(
        take_calls(),
        [
            "before_a",
            "start:false:7",
            "observed-cancel",
            "guard-dropped",
            "after_a",
            "finally_a:true",
        ]
    );
}

/// An async leaf on the synchronous captured path is rejected as a
/// general failure without being polled; finally hooks still run.
#[test]
fn async_leaf_is_rejected_on_the_sync_path_without_polling() {
    let _serial = SERIAL.lock().unwrap();

    #[command]
    async fn greet() -> String {
        record("handler");
        "ran".to_string()
    }

    let commands = Commands::compose(|commands| {
        commands.register(greet::COMMAND);
    })
    .unwrap();
    let hooks = Hooks::compose(|hooks| {
        hooks.register(before_a::HOOK);
        hooks.register(finally_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(hooks)
        .commands(commands)
        .unwrap();

    let outcome = app.try_run_with_args(["tool", "greet"]);

    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert!(
        outcome.stderr.contains("requires an async execution path"),
        "mode rejection missing: {:?}",
        outcome.stderr
    );
    assert_eq!(take_calls(), ["finally_a:false"]);
}

/// The caller-polled async path completes a composed root (DI +
/// hooks) with the same lifecycle order as the synchronous path.
#[test]
fn composed_async_root_completes_on_the_caller_polled_path() {
    let _serial = SERIAL.lock().unwrap();

    #[command]
    async fn greet(config: declarations::Config) -> String {
        record("handler");
        format!("async:{}", config.0)
    }

    let hooks = Hooks::compose(|hooks| {
        hooks.register(before_a::HOOK);
        hooks.register(after_a::HOOK);
        hooks.register(finally_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .services(frozen_config())
        .hooks(hooks)
        .root(greet::COMMAND)
        .unwrap();

    fn complete<T>(future: impl Future<Output = T>) -> T {
        let mut future = Box::pin(future);
        let mut context = Context::from_waker(Waker::noop());
        match future.as_mut().poll(&mut context) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("composed async invocation stayed pending"),
        }
    }

    let outcome = complete(execute_root_async(&app, None, ["tool"]))
        .expect("composed async invocation failed");
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected the handler result to be returned");
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "async:7");
    assert_eq!(
        take_calls(),
        ["before_a", "handler", "after_a", "finally_a:false"]
    );
}

/// With the multithread flavor declared, the captured in-process
/// path polls async leaves on its Tokio path with the same
/// lifecycle (finally hooks included).
#[cfg(feature = "tokio-multithread")]
#[test]
fn composed_async_leaf_completes_via_the_multithread_captured_path() {
    let _serial = SERIAL.lock().unwrap();

    #[command]
    async fn greet(#[arg] name: String) -> String {
        record("handler");
        format!("hello {name}")
    }

    let hooks = Hooks::compose(|hooks| {
        hooks.register(finally_a::HOOK);
    })
    .unwrap();
    let app = Application::new("tool")
        .tokio_multithread()
        .hooks(hooks)
        .root(greet::COMMAND)
        .unwrap();

    let outcome = app.try_run_with_args(["tool", "ada"]);

    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "hello ada\n");
    assert_eq!(outcome.stderr, "");
    assert_eq!(take_calls(), ["handler", "finally_a:false"]);
}
