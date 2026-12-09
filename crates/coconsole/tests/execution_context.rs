//! Invocation-scoped execution context: the facade builds one context per
//! invocation at dispatch, adapters can read its metadata and capabilities,
//! and concurrent invocations never share it.

use std::{
    future::Future,
    sync::atomic::{AtomicUsize, Ordering},
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

use coconsole::{
    __internal::{
        Availability, Capability, ExecutionMode, Invocation, LifecyclePhase, ParseOutcome, Parser,
        SyncOutcome, execute_nested, execute_nested_async, execute_root, execute_root_async,
        generated_invocation_context,
    },
    Application, Commands, command,
};

/// Poll a future that is expected to complete without real I/O.
///
/// Bounded on purpose: a stalled future fails the test after the deadline
/// instead of spinning this thread forever. The futures exercised here
/// are ready immediately, so the sleep only guards a broken future.
fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = Box::pin(future);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(output) => return output,
            Poll::Pending => {
                assert!(
                    Instant::now() < deadline,
                    "future did not complete within the block_on deadline"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

#[test]
fn generated_context_carries_dispatch_metadata_and_mode_capability() {
    let input = Invocation::default();

    let sync = generated_invocation_context("tool", &input, ExecutionMode::Sync);
    assert_eq!(sync.identity().name(), "tool");
    assert!(sync.command_path().is_empty());
    assert_eq!(sync.mode(), ExecutionMode::Sync);
    assert_eq!(sync.phase(), LifecyclePhase::Before);
    assert_eq!(
        sync.capability(Capability::Async),
        Some(Availability::Unavailable)
    );

    let mut async_context = generated_invocation_context("tool", &input, ExecutionMode::Async);
    assert_eq!(async_context.mode(), ExecutionMode::Async);
    assert_eq!(
        async_context.capability(Capability::Async),
        Some(Availability::Available)
    );

    // Mutating one context leaves the other untouched.
    assert!(async_context.set_phase(LifecyclePhase::After));
    assert_eq!(sync.phase(), LifecyclePhase::Before);
    assert_eq!(async_context.phase(), LifecyclePhase::After);
}

#[test]
fn facade_invocations_keep_executing_with_a_context_per_invocation() {
    static SYNC_CALLS: AtomicUsize = AtomicUsize::new(0);
    static ASYNC_CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    fn sync_leaf(#[arg] label: String) -> String {
        SYNC_CALLS.fetch_add(1, Ordering::SeqCst);
        format!("sync:{label}")
    }

    #[command]
    async fn async_leaf(#[arg] label: String) -> String {
        ASYNC_CALLS.fetch_add(1, Ordering::SeqCst);
        format!("async:{label}")
    }

    let commands = Commands::compose(|commands| {
        commands.register(sync_leaf::COMMAND);
        commands.register(async_leaf::COMMAND);
    })
    .unwrap();

    let outcome = execute_nested(
        "tool",
        &commands,
        &[],
        None,
        None,
        None,
        ["tool", "sync-leaf", "a"],
    )
    .unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "sync:a");

    let outcome = block_on(execute_nested_async(
        "tool",
        &commands,
        &[],
        None,
        None,
        None,
        ["tool", "async-leaf", "b"],
    ))
    .unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "async:b");
    assert_eq!(SYNC_CALLS.load(Ordering::SeqCst), 1);
    assert_eq!(ASYNC_CALLS.load(Ordering::SeqCst), 1);

    // Help on either path stays display-only and constructs no invocation.
    for outcome in [
        execute_nested("tool", &commands, &[], None, None, None, ["tool", "--help"]).unwrap(),
        block_on(execute_nested_async(
            "tool",
            &commands,
            &[],
            None,
            None,
            None,
            ["tool", "--help"],
        ))
        .unwrap(),
    ] {
        assert!(matches!(outcome, SyncOutcome::Display(_)));
    }
    assert_eq!(SYNC_CALLS.load(Ordering::SeqCst), 1);
    assert_eq!(ASYNC_CALLS.load(Ordering::SeqCst), 1);
}

#[test]
fn root_invocations_execute_on_both_paths_with_their_own_context() {
    #[command]
    fn root_leaf() -> String {
        "root".to_owned()
    }

    let app = Application::new("tool").root(root_leaf::COMMAND).unwrap();

    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "root");

    let outcome = block_on(execute_root_async(&app, None, ["tool"])).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "root");
}

#[test]
fn nested_context_keeps_parsed_command_path() {
    #[command]
    fn leaf(#[arg] label: String) -> String {
        label
    }

    let commands = Commands::compose(|commands| {
        commands.register(leaf::COMMAND);
    })
    .unwrap();

    let parsed = Parser::nested("tool", &commands, &[])
        .unwrap()
        .parse(["tool", "leaf", "value"])
        .unwrap();
    let ParseOutcome::Invoke(input) = parsed else {
        panic!("expected an invocation");
    };
    assert_eq!(input.path(), ["leaf"]);

    let context = generated_invocation_context("tool", &input, ExecutionMode::Async);
    assert_eq!(context.command_path(), ["leaf"]);
    assert_eq!(
        context.capability(Capability::Async),
        Some(Availability::Available)
    );
    assert_eq!(context.capability(Capability::Json), None);
}

#[test]
fn concurrent_invocations_do_not_share_context_state() {
    use std::sync::{Arc, Barrier};

    #[command]
    fn leaf(#[arg] label: String) -> String {
        format!("leaf:{label}")
    }

    let barrier = Arc::new(Barrier::new(4));
    let handles: Vec<_> = (0..4)
        .map(|index| {
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                let commands = Commands::compose(|commands| {
                    commands.register(leaf::COMMAND);
                })
                .unwrap();
                barrier.wait();
                let label = format!("t{index}");
                let outcome = execute_nested(
                    "tool",
                    &commands,
                    &[],
                    None,
                    None,
                    None,
                    ["tool", "leaf", label.as_str()],
                )
                .unwrap();
                let SyncOutcome::Returned(value) = outcome else {
                    panic!("expected native handler result");
                };
                *value.downcast::<String>().unwrap()
            })
        })
        .collect();
    for (index, handle) in handles.into_iter().enumerate() {
        assert_eq!(handle.join().unwrap(), format!("leaf:t{index}"));
    }
}
