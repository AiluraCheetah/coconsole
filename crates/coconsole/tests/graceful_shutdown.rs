//! Graceful shutdown (#213): a shutdown request is cooperative
//! cancellation on the invocation's shared token. Work in flight
//! observes the request at its own points, finalizes, and releases
//! resources through RAII before finally hooks run in reverse
//! registration order. Repeated requests are idempotent and never
//! interrupt finalization; requests after completion change nothing
//! and never leak into the next invocation.

use std::{
    future::Future,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

use coconsole::__internal::{SyncOutcome, execute_nested, execute_nested_async};
use coconsole::{CancellationToken, CommandError, Commands, HookSet, Hooks, command, finally};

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

/// First-registered finally hook; runs last (reverse order).
#[finally]
pub fn finally_a(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
    record(format!("finally_a:{}", token.is_cancelled()));
    Ok(())
}

/// Second-registered finally hook; runs first (reverse order).
#[finally]
pub fn finally_b(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
    record(format!("finally_b:{}", token.is_cancelled()));
    Ok(())
}

/// A finally hook that repeats the shutdown request while
/// finalization is already running.
#[finally]
pub fn finally_repeating(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
    record(format!("finally_repeating:{}", token.is_cancelled()));
    token.cancel();
    token.cancel();
    Ok(())
}

/// Reduces an executor outcome to a `Send` fact for cross-thread
/// assertions: `"ok"`, the handler error's message, or a marker for
/// an executor-level/unexpected outcome.
fn outcome_message(outcome: Result<SyncOutcome, CommandError>) -> String {
    match outcome {
        Ok(SyncOutcome::Returned(value)) => {
            match *value.downcast::<Result<(), CommandError>>().unwrap() {
                Ok(()) => "ok".to_string(),
                Err(error) => error.message().to_string(),
            }
        }
        Ok(_) => "unexpected-outcome".to_string(),
        Err(error) => format!("executor-error:{}", error.message()),
    }
}

fn shutdown_hooks() -> HookSet {
    Hooks::compose(|hooks| {
        hooks.register(finally_a::HOOK);
        hooks.register(finally_b::HOOK);
    })
    .unwrap()
}

/// Shutdown during synchronous execution: the request reaches the
/// active handler through the shared token, the handler observes it,
/// finalizes cooperatively, its RAII guard drops as the handler
/// frame exits, and finally hooks then run in reverse registration
/// order. The handler's own error stays primary.
#[test]
fn sync_shutdown_during_execution_finalizes_in_order() {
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
    fn leaf(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
        let _guard = Guard;
        record("handler-start");
        *CAPTURED.lock().unwrap() = Some(token.clone());
        STARTED.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !token.is_cancelled() {
            assert!(
                Instant::now() < deadline,
                "handler never observed the shutdown request"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        record("handler-observed-cancel");
        record("handler-finalized");
        Err(CommandError::general("work stopped on shutdown"))
    }

    let commands = Commands::compose(|commands| {
        commands.register(leaf::COMMAND);
    })
    .unwrap();
    let hooks = shutdown_hooks();
    take_calls();

    std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            outcome_message(execute_nested(
                "tool",
                &commands,
                &[],
                None,
                Some(&hooks),
                None,
                ["tool", "leaf"],
            ))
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
        let message = worker.join().expect("worker thread panicked");
        assert_eq!(message, "work stopped on shutdown");
    });

    assert_eq!(
        take_calls(),
        [
            "handler-start",
            "handler-observed-cancel",
            "handler-finalized",
            "guard-dropped",
            "finally_b:true",
            "finally_a:true",
        ]
    );
}

/// Shutdown during asynchronous awaited work: the handler wakes,
/// finalizes cooperatively, and its own `Ok` outcome is preserved —
/// observing cancellation while running does not rewrite success
/// into failure. Repeated requests before the wake are idempotent.
#[test]
fn async_shutdown_during_await_preserves_handler_outcome() {
    let _serial = SERIAL.lock().unwrap();
    static CAPTURED: Mutex<Option<CancellationToken>> = Mutex::new(None);

    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            record("guard-dropped");
        }
    }

    #[command]
    async fn leaf(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
        let _guard = Guard;
        *CAPTURED.lock().unwrap() = Some(token.clone());
        record("handler-awaiting");
        token.cancelled().await;
        record("handler-observed-cancel");
        record("handler-finalized");
        Ok(())
    }

    let commands = Commands::compose(|commands| {
        commands.register(leaf::COMMAND);
    })
    .unwrap();
    let hooks = shutdown_hooks();
    take_calls();

    let mut future = Box::pin(execute_nested_async(
        "tool",
        &commands,
        &[],
        None,
        Some(&hooks),
        None,
        ["tool", "leaf"],
    ));
    let mut context = Context::from_waker(Waker::noop());
    assert!(matches!(future.as_mut().poll(&mut context), Poll::Pending));

    let source = CAPTURED
        .lock()
        .unwrap()
        .clone()
        .expect("handler captured its token before awaiting");
    source.cancel();
    source.cancel();

    let outcome = match future.as_mut().poll(&mut context) {
        Poll::Ready(outcome) => outcome,
        Poll::Pending => panic!("handler stayed pending after shutdown"),
    };
    let SyncOutcome::Returned(value) = outcome.expect("executor outcome") else {
        panic!("expected the handler result to be returned");
    };
    let result = *value.downcast::<Result<(), CommandError>>().unwrap();
    assert!(
        result.is_ok(),
        "handler outcome must be preserved: {result:?}"
    );
    assert_eq!(
        take_calls(),
        [
            "handler-awaiting",
            "handler-observed-cancel",
            "handler-finalized",
            "guard-dropped",
            "finally_b:true",
            "finally_a:true",
        ]
    );
}

/// Repeated shutdown requests — from outside during execution and
/// from a finally hook during finalization — are idempotent: every
/// finally hook still runs in order and the primary outcome is
/// unchanged. Nothing forces termination mid-finalization.
#[test]
fn repeated_requests_do_not_interrupt_finalization() {
    let _serial = SERIAL.lock().unwrap();
    static CAPTURED: Mutex<Option<CancellationToken>> = Mutex::new(None);
    static STARTED: AtomicBool = AtomicBool::new(false);

    #[command]
    fn leaf(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
        record("handler-start");
        *CAPTURED.lock().unwrap() = Some(token.clone());
        STARTED.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !token.is_cancelled() {
            assert!(
                Instant::now() < deadline,
                "handler never observed the shutdown request"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        record("handler-observed-cancel");
        Err(CommandError::general("primary stopped"))
    }

    let commands = Commands::compose(|commands| {
        commands.register(leaf::COMMAND);
    })
    .unwrap();
    let hooks = Hooks::compose(|hooks| {
        hooks.register(finally_a::HOOK);
        hooks.register(finally_repeating::HOOK);
    })
    .unwrap();
    take_calls();

    std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            outcome_message(execute_nested(
                "tool",
                &commands,
                &[],
                None,
                Some(&hooks),
                None,
                ["tool", "leaf"],
            ))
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
        source.cancel();
        source.cancel();
        let message = worker.join().expect("worker thread panicked");
        assert_eq!(message, "primary stopped");
    });

    assert_eq!(
        take_calls(),
        [
            "handler-start",
            "handler-observed-cancel",
            "finally_repeating:true",
            "finally_a:true",
        ]
    );
}

/// Requests after completion are deterministic no-ops: cancelling
/// the finished invocation's token repeatedly changes nothing, and
/// the next invocation runs with a fresh, uncancelled token.
#[test]
fn requests_after_completion_do_not_affect_the_next_invocation() {
    let _serial = SERIAL.lock().unwrap();
    static CAPTURED: Mutex<Option<CancellationToken>> = Mutex::new(None);

    #[command]
    fn leaf(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
        record(format!("handler-start:{}", token.is_cancelled()));
        *CAPTURED.lock().unwrap() = Some(token);
        Ok(())
    }

    let commands = Commands::compose(|commands| {
        commands.register(leaf::COMMAND);
    })
    .unwrap();
    let hooks = shutdown_hooks();

    take_calls();
    let first = execute_nested(
        "tool",
        &commands,
        &[],
        None,
        Some(&hooks),
        None,
        ["tool", "leaf"],
    )
    .unwrap();
    assert!(matches!(first, SyncOutcome::Returned(_)));
    assert_eq!(
        take_calls(),
        ["handler-start:false", "finally_b:false", "finally_a:false"]
    );

    // The invocation is complete: repeated requests land on a dead
    // token and must not retroactively change its outcome.
    let finished = CAPTURED
        .lock()
        .unwrap()
        .clone()
        .expect("handler published its token");
    finished.cancel();
    finished.cancel();
    assert!(finished.is_cancelled());

    take_calls();
    let second = execute_nested(
        "tool",
        &commands,
        &[],
        None,
        Some(&hooks),
        None,
        ["tool", "leaf"],
    )
    .unwrap();
    let SyncOutcome::Returned(value) = second else {
        panic!("expected the handler result to be returned");
    };
    let result = *value.downcast::<Result<(), CommandError>>().unwrap();
    assert!(
        result.is_ok(),
        "second invocation must run unaffected: {result:?}"
    );
    assert_eq!(
        take_calls(),
        ["handler-start:false", "finally_b:false", "finally_a:false"]
    );
}
