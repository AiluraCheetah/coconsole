//! Cooperative cancellation: macro handlers and hooks receive the
//! invocation token through `#[cancellation]`; dispatch observes a request
//! made before handler work starts, and an async handler observes one
//! during awaited work, releasing RAII guards on the way out.

use std::{
    future::Future,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, Waker},
};

use coconsole::__internal::{SyncOutcome, execute_nested, execute_nested_async};
use coconsole::{CancellationToken, CommandError, Commands, Hooks, command};

mod cancelling_hooks {
    use std::sync::Mutex;

    use coconsole::{CancellationToken, CommandError, before, finally};

    pub static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

    pub fn record(value: impl Into<String>) {
        CALLS.lock().unwrap().push(value.into());
    }

    pub fn take_calls() -> Vec<String> {
        core::mem::take(&mut *CALLS.lock().unwrap())
    }

    #[before]
    pub fn request_cancellation(
        #[cancellation] token: CancellationToken,
    ) -> Result<(), CommandError> {
        record("before");
        token.cancel();
        Ok(())
    }

    #[finally]
    pub fn observe_cancellation(
        #[cancellation] token: CancellationToken,
    ) -> Result<(), CommandError> {
        record(format!("finally:{}", token.is_cancelled()));
        Ok(())
    }
}

#[test]
fn sync_handler_receives_the_invocation_token() {
    static CAPTURED: Mutex<Option<CancellationToken>> = Mutex::new(None);
    static GUARD_DROPPED: AtomicBool = AtomicBool::new(false);

    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            GUARD_DROPPED.store(true, Ordering::SeqCst);
        }
    }

    #[command]
    fn leaf(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
        let _guard = Guard;
        assert!(!token.is_cancelled());
        *CAPTURED.lock().unwrap() = Some(token);
        Ok(())
    }

    let commands = Commands::compose(|commands| {
        commands.register(leaf::COMMAND);
    })
    .unwrap();

    let outcome =
        execute_nested("tool", &commands, &[], None, None, None, ["tool", "leaf"]).unwrap();

    assert!(matches!(outcome, SyncOutcome::Returned(_)));
    assert!(GUARD_DROPPED.load(Ordering::SeqCst));
    let captured = CAPTURED
        .lock()
        .unwrap()
        .clone()
        .expect("handler received a token");
    assert!(!captured.is_cancelled());
    captured.cancel();
    assert!(captured.is_cancelled());
}

#[test]
fn before_hook_request_skips_handler_and_finally_observes_cancellation() {
    #[command]
    fn leaf(#[cancellation] _token: CancellationToken) -> Result<(), CommandError> {
        cancelling_hooks::record("handler");
        Ok(())
    }

    let commands = Commands::compose(|commands| {
        commands.register(leaf::COMMAND);
    })
    .unwrap();
    let hooks = Hooks::compose(|hooks| {
        hooks.register(cancelling_hooks::request_cancellation::HOOK);
        hooks.register(cancelling_hooks::observe_cancellation::HOOK);
    })
    .unwrap();
    cancelling_hooks::take_calls();

    let error = execute_nested(
        "tool",
        &commands,
        &[],
        None,
        Some(&hooks),
        None,
        ["tool", "leaf"],
    )
    .unwrap_err();

    assert_eq!(error.message(), "invocation cancelled");
    assert_eq!(cancelling_hooks::take_calls(), ["before", "finally:true"]);
}

#[test]
fn async_handler_wakes_during_await_and_releases_its_guard() {
    static CAPTURED: Mutex<Option<CancellationToken>> = Mutex::new(None);
    static GUARD_DROPPED: AtomicBool = AtomicBool::new(false);

    #[command]
    async fn leaf(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
        struct Guard;
        impl Drop for Guard {
            fn drop(&mut self) {
                GUARD_DROPPED.store(true, Ordering::SeqCst);
            }
        }
        *CAPTURED.lock().unwrap() = Some(token.clone());
        let _guard = Guard;
        token.cancelled().await;
        Err(CommandError::general("cancelled"))
    }

    let commands = Commands::compose(|commands| {
        commands.register(leaf::COMMAND);
    })
    .unwrap();

    let mut future = Box::pin(execute_nested_async(
        "tool",
        &commands,
        &[],
        None,
        None,
        None,
        ["tool", "leaf"],
    ));
    let mut context = Context::from_waker(Waker::noop());
    assert!(matches!(future.as_mut().poll(&mut context), Poll::Pending));
    assert!(!GUARD_DROPPED.load(Ordering::SeqCst));

    let source = CAPTURED
        .lock()
        .unwrap()
        .clone()
        .expect("handler captured its token before awaiting");
    assert!(!source.is_cancelled());
    source.cancel();

    let outcome = match future.as_mut().poll(&mut context) {
        Poll::Ready(outcome) => outcome,
        Poll::Pending => panic!("handler stayed pending after cancellation"),
    };
    // A handler returning `Err` surfaces at this layer as a returned
    // `Result<_, CommandError>` value; the output layer renders it as the error.
    let SyncOutcome::Returned(value) = outcome.expect("executor outcome") else {
        panic!("expected the handler result to be returned");
    };
    let result = *value.downcast::<Result<(), CommandError>>().unwrap();
    let error = result.unwrap_err();
    assert_eq!(error.message(), "cancelled");
    assert!(GUARD_DROPPED.load(Ordering::SeqCst));
}
