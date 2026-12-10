//! Signal probe fixture for the facade's `signal_cancellation`
//! integration test (#212). The test spawns this binary, waits for its
//! `ready` line, sends a real process signal, and asserts the handler
//! observed cancellation through its token.
//!
//! The probe mode comes from `COCONSOLE_SIGNAL_PROBE` (`sync`, `async`,
//! or `tokio` when the fixture's `tokio` feature is on).

use std::io::Write;

use coconsole::{Application, CancellationToken, CommandError, Commands, command};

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

#[command]
async fn wait_async(#[cancellation] token: CancellationToken) -> Result<(), CommandError> {
    ready();
    token.cancelled().await;
    println!("cancelled-observed");
    Err(CommandError::general("probe cancellation observed"))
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
