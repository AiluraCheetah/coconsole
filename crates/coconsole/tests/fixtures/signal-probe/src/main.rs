//! Signal probe fixture for the facade's `signal_cancellation`
//! integration test. The test spawns this binary, waits for its
//! `ready` line, sends a real process signal, and asserts the handler
//! observed cancellation through its token.
//!
//! The probe mode comes from `COCONSOLE_SIGNAL_PROBE` (`sync`, `async`,
//! or `tokio` when the fixture's `tokio` feature is on).

use std::io::Write;

use coconsole::{Application, CancellationToken, CommandError, Commands, Hooks, command, finally};

fn ready() {
    println!("ready");
    let _ = std::io::stdout().flush();
}

#[command]
fn wait_sync(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
    ready();
    while !token.is_cancelled() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    println!("cancelled-observed");
    Err(CommandError::general("probe cancellation observed"))
}

/// Persistent-loop leaf: fast ticks complete immediately;
/// the `wait` tick stays in flight until cancellation, so the test
/// signal provably lands inside a `try_run_with_args` invocation of
/// the consumer loop in `persistent` mode below.
#[command]
fn tick_persistent(
    #[arg] label: String,
    #[cancellation] token: CancellationToken,
) -> Result<(), CommandError> {
    // Persistent-loop leaf (#214).
    if label == "wait" {
        println!("waiting");
        let _ = std::io::stdout().flush();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while !token.is_cancelled() {
            assert!(
                std::time::Instant::now() < deadline,
                "waiting tick never observed cancellation"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        println!("cancelled-observed");
        let _ = std::io::stdout().flush();
        Err(CommandError::general("probe cancellation observed"))
    } else {
        println!("tick-{label}");
        let _ = std::io::stdout().flush();
        Ok(())
    }
}

#[command]
async fn wait_async(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
    ready();
    token.cancelled().await;
    println!("cancelled-observed");
    Err(CommandError::general("probe cancellation observed"))
}

/// Finally hook for the `shutdown-finally` mode: announces
/// finalization, stays active until the parent test releases it, then
/// completes. Without a release path it falls back to a fixed linger.
#[finally]
fn finally_linger(#[cancellation] _token: CancellationToken) -> Result<(), CommandError> {
    // Finally hook for the `shutdown-finally` mode (#213).
    println!("finally-started");
    let _ = std::io::stdout().flush();
    wait_for_finalization_release();
    println!("finally-completed");
    let _ = std::io::stdout().flush();
    Ok(())
}

/// Holds finalization open until the parent creates the release file
/// named by `COCONSOLE_FINALLY_RELEASE`, so the second test signal
/// provably arrives mid-finalization regardless of scheduling delays
/// (bounded so a dead parent cannot wedge the probe forever). A short
/// grace after release lets the signal handler run before completion.
fn wait_for_finalization_release() {
    match std::env::var("COCONSOLE_FINALLY_RELEASE") {
        Ok(path) => {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
            while !std::path::Path::new(&path).exists() && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        Err(_) => std::thread::sleep(std::time::Duration::from_millis(1500)),
    }
}

#[cfg(feature = "tokio")]
#[command]
async fn wait_tokio(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
    ready();
    token.cancelled().await;
    println!("cancelled-observed");
    Err(CommandError::general("probe cancellation observed"))
}

fn main() -> std::process::ExitCode {
    match std::env::var("COCONSOLE_SIGNAL_PROBE").as_deref() {
        Ok("async") => {
            let root = Application::new("signal-probe")
                .signals()
                .root(wait_async::COMMAND)
                .unwrap();
            block_on(root.run_async())
        }
        Ok("tokio") => {
            #[cfg(feature = "tokio")]
            {
                let root = Application::new("signal-probe")
                    .signals()
                    .root(wait_tokio::COMMAND)
                    .unwrap();
                root.run_tokio()
            }
            #[cfg(not(feature = "tokio"))]
            {
                eprintln!("tokio probe requires the fixture tokio feature");
                std::process::ExitCode::from(2)
            }
        }
        Ok("tree") => {
            let commands = Commands::compose(|commands| {
                commands.register(wait_sync::COMMAND);
            })
            .unwrap();
            let app = Application::new("signal-probe")
                .signals()
                .commands(commands)
                .unwrap();
            app.run()
        }
        Ok("shutdown-finally") => {
            let hooks = Hooks::compose(|hooks| {
                hooks.register(finally_linger::HOOK);
            })
            .unwrap();
            let root = Application::new("signal-probe")
                .signals()
                .hooks(hooks)
                .root(wait_sync::COMMAND)
                .unwrap();
            root.run()
        }
        Ok("persistent") => {
            // Consumer-owned loop (#214): main owns iteration,
            // pacing and the stop policy; the framework only runs
            // one invocation per call. The `wait` iteration is in
            // flight when the test signal arrives.
            let commands = Commands::compose(|commands| {
                commands.register(tick_persistent::COMMAND);
            })
            .unwrap();
            let app = Application::new("signal-probe")
                .signals()
                .commands(commands)
                .unwrap();
            let mut exit = std::process::ExitCode::SUCCESS;
            for label in ["a", "b", "wait"] {
                let outcome = app.try_run_with_args(["signal-probe", "tick-persistent", label]);
                if outcome.exit_code != std::process::ExitCode::SUCCESS {
                    println!("loop-stopped");
                    let _ = std::io::stdout().flush();
                    exit = outcome.exit_code;
                    break;
                }
            }
            exit
        }
        Ok("sync-nooptin") => {
            let root = Application::new("signal-probe")
                .root(wait_sync::COMMAND)
                .unwrap();
            root.run()
        }
        _ => {
            let root = Application::new("signal-probe")
                .signals()
                .root(wait_sync::COMMAND)
                .unwrap();
            root.run()
        }
    }
}

/// Minimal caller-owned executor for the async probe: polls until
/// ready, parking the thread between polls. Token cancellation wakes
/// the parked poll from the signal-handler thread.
fn block_on<F>(future: F) -> std::process::ExitCode
where
    F: std::future::Future<Output = std::process::ExitCode>,
{
    // Downstream-shaped fixture (own workspace, facade-only path dependency):
    // the park/unpark waker is load-bearing for signal delivery, so this
    // local poll cannot use the shared noop-waker helper; the copy is
    // deliberate (#307).
    use std::{
        sync::Arc,
        task::{Context, Poll, Wake, Waker},
    };

    struct Parker(std::thread::Thread);
    impl Wake for Parker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    let waker = Waker::from(Arc::new(Parker(std::thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = Box::pin(future);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(code) => return code,
            Poll::Pending => std::thread::park(),
        }
    }
}
