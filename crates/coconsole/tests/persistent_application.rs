//! Consumer-owned persistent applications (#214, SPEC-23): the
//! consumer owns the loop — polling, scheduling, restart and
//! supervision policy — and drives repeated invocations of one
//! composed application through the public `try_run_with_args` entry
//! points. The framework starts no loop, supervisor, scheduler or
//! queue; each call is one independent invocation with a fresh
//! cancellation token, per-call hooks, and the shared frozen
//! registry. Cancellation of an in-flight iteration (the graceful
//! shutdown channel of #213) ends that iteration cooperatively, the
//! consumer loop reacts, and the next invocation starts clean.

use std::{
    process::ExitCode,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use coconsole::{
    Application, CancellationToken, CommandError, Commands, HookSet, Hooks, command, finally,
};

/// Tests that record through the shared recorder serialize on this
/// lock so parallel test threads cannot interleave their records.
static SERIAL: Mutex<()> = Mutex::new(());

pub static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn record(value: impl Into<String>) {
    CALLS.lock().unwrap().push(value.into());
}

pub fn take_calls() -> Vec<String> {
    core::mem::take(&mut *CALLS.lock().unwrap())
}

/// Finally hook recording the token state of each invocation.
#[finally]
pub fn record_finally(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
    record(format!("finally:{}", token.is_cancelled()));
    Ok(())
}

fn finally_hooks() -> HookSet {
    Hooks::compose(|hooks| {
        hooks.register(record_finally::HOOK);
    })
    .unwrap()
}

/// The consumer loop itself: one composed application, invoked again
/// and again by consumer code, for as long as the consumer's own
/// condition holds. No framework loop runs anywhere in this test.
#[test]
fn consumer_loop_reinvokes_one_composed_application() {
    let _serial = SERIAL.lock().unwrap();

    #[command]
    fn tick(#[arg] label: String, #[cancellation] token: CancellationToken) -> String {
        record(format!("tick:{label}:{}", token.is_cancelled()));
        format!("ran:{label}")
    }

    let commands = Commands::compose(|commands| {
        commands.register(tick::COMMAND);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(finally_hooks())
        .commands(commands)
        .unwrap();

    // Consumer-owned loop: the consumer picks the work items, the
    // pacing, and the stop condition (its own token / item list).
    let shutdown = CancellationToken::new();
    let mut outcomes = Vec::new();
    for label in ["a", "b", "c"] {
        if shutdown.is_cancelled() {
            break;
        }
        outcomes.push(app.try_run_with_args(["tool", "tick", label]));
    }

    assert_eq!(
        outcomes
            .iter()
            .map(|outcome| (outcome.exit_code, outcome.stdout.as_str()))
            .collect::<Vec<_>>(),
        [
            (ExitCode::SUCCESS, "ran:a\n"),
            (ExitCode::SUCCESS, "ran:b\n"),
            (ExitCode::SUCCESS, "ran:c\n"),
        ]
    );
    assert!(outcomes.iter().all(|outcome| outcome.stderr.is_empty()));
    // Hooks ran per invocation, each on a fresh, uncancelled token:
    // nothing leaks from one iteration into the next.
    assert_eq!(
        take_calls(),
        [
            "tick:a:false",
            "finally:false",
            "tick:b:false",
            "finally:false",
            "tick:c:false",
            "finally:false",
        ]
    );
}

/// Cancellation during an iteration, requested through the in-flight
/// invocation's token (the #213 shutdown channel): the iteration
/// finalizes cooperatively, its finally hooks run, the consumer
/// loop observes the failed outcome and exits by its own policy —
/// and a later invocation on the same application starts on a
/// fresh, uncancelled token.
#[test]
fn cancellation_ends_the_iteration_and_the_next_one_starts_fresh() {
    let _serial = SERIAL.lock().unwrap();
    static CAPTURED: Mutex<Option<CancellationToken>> = Mutex::new(None);
    static STARTED: AtomicBool = AtomicBool::new(false);

    #[command]
    fn work(
        #[arg] mode: String,
        #[cancellation] token: CancellationToken,
    ) -> Result<(), CommandError> {
        record(format!("start:{}", token.is_cancelled()));
        *CAPTURED.lock().unwrap() = Some(token.clone());
        STARTED.store(true, Ordering::SeqCst);
        if mode == "wait" {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !token.is_cancelled() {
                assert!(
                    Instant::now() < deadline,
                    "handler never observed the cancellation request"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            record("observed-cancel");
            return Err(CommandError::general("work stopped on shutdown"));
        }
        record("completed");
        Ok(())
    }

    let commands = Commands::compose(|commands| {
        commands.register(work::COMMAND);
    })
    .unwrap();
    let app = Application::new("tool")
        .hooks(finally_hooks())
        .commands(commands)
        .unwrap();
    take_calls();

    // The consumer loop runs on its own thread; its stop policy is
    // its own shutdown token plus the invocation outcome.
    let loop_shutdown = CancellationToken::new();
    let loop_outcome = std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let mut iterations = 0;
            while !loop_shutdown.is_cancelled() {
                iterations += 1;
                assert!(iterations <= 10, "consumer loop never exited");
                let outcome = app.try_run_with_args(["tool", "work", "wait"]);
                record(format!(
                    "iteration-done:{}:{}",
                    outcome.exit_code == ExitCode::SUCCESS,
                    outcome.stderr.trim()
                ));
                if outcome.exit_code != ExitCode::SUCCESS {
                    break;
                }
            }
            record("loop-exit");
            iterations
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while !STARTED.load(Ordering::SeqCst) {
            assert!(Instant::now() < deadline, "handler never started");
            std::thread::sleep(Duration::from_millis(1));
        }
        let source = CAPTURED
            .lock()
            .unwrap()
            .clone()
            .expect("handler published its token before starting work");
        source.cancel();
        loop_shutdown.cancel();
        worker.join().expect("consumer loop thread panicked")
    });
    assert_eq!(loop_outcome, 1);

    // The cancelled invocation is fully finished: requesting
    // cancellation again lands on a dead token and must not leak
    // into the next invocation of the same application.
    CAPTURED
        .lock()
        .unwrap()
        .clone()
        .expect("token published")
        .cancel();
    let next = app.try_run_with_args(["tool", "work", "once"]);
    assert_eq!(next.exit_code, ExitCode::SUCCESS);
    assert_eq!(
        take_calls(),
        [
            "start:false",
            "observed-cancel",
            "finally:true",
            "iteration-done:false:work stopped on shutdown",
            "loop-exit",
            "start:false",
            "completed",
            "finally:false",
        ]
    );
}

/// The standalone root is reusable the same way: repeated in-process
/// invocations of one composed root, help included as display-only.
#[test]
fn consumer_loop_reinvokes_one_composed_root() {
    let _serial = SERIAL.lock().unwrap();

    #[command]
    fn greet(#[arg] name: String) -> String {
        format!("hello {name}")
    }

    let app = Application::new("tool").root(greet::COMMAND).unwrap();

    let mut stdout = Vec::new();
    for name in ["ada", "grace"] {
        let outcome = app.try_run_with_args(["tool", name]);
        assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
        assert_eq!(outcome.stderr, "");
        stdout.push(outcome.stdout);
    }
    assert_eq!(stdout, ["hello ada\n", "hello grace\n"]);

    let help = app.try_run_with_args(["tool", "--help"]);
    assert_eq!(help.exit_code, ExitCode::SUCCESS);
    assert!(
        help.stdout.contains("Usage: tool"),
        "root help missing from output: {:?}",
        help.stdout
    );
}

/// With the multithread flavor opted into, repeated in-process
/// invocations take the Tokio path per call and stay reusable.
#[cfg(feature = "tokio-multithread")]
#[test]
fn consumer_loop_reinvokes_one_composed_root_on_the_tokio_path() {
    #[command]
    fn greet(#[arg] name: String) -> String {
        format!("hello {name}")
    }

    let app = Application::new("tool")
        .tokio_multithread()
        .root(greet::COMMAND)
        .unwrap();

    for name in ["ada", "grace"] {
        let outcome = app.try_run_with_args(["tool", name]);
        assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
        assert_eq!(outcome.stdout, format!("hello {name}\n"));
    }
}
