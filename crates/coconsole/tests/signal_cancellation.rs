//! Live-signal integration tests: the `signals`-opted-in probe
//! binary prints `ready`, the test sends a real process signal, and the
//! handler must observe cooperative cancellation through its token and
//! exit with the probe's own error (exit 1).
//!
//! Sending signals to a child is Unix-only here (`kill`); on Windows the
//! console-interrupt path is covered by registration/unit checks, not a
//! live interrupt.

#![cfg(feature = "signals")]

#[cfg(unix)]
use std::{
    io::{BufRead, BufReader, Read},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, Sender, channel},
    time::{Duration, Instant},
};

/// The probe is a downstream fixture crate (`tests/fixtures/signal-probe`):
/// a real consumer shape, because the facade's own in-package targets
/// cannot use `#[command]`. The probe builds once per test process
/// (incremental afterwards) into the fixture's own `target` directory.
#[cfg(unix)]
fn probe_path() -> PathBuf {
    use std::{path::Path, sync::OnceLock};

    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT
        .get_or_init(|| {
            let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/signal-probe");
            let target_dir = fixture.join("target");
            let mut build = Command::new(env!("CARGO"));
            build
                .args(["build", "--manifest-path"])
                .arg(fixture.join("Cargo.toml"))
                .args(["--target-dir"])
                .arg(&target_dir);
            if cfg!(feature = "tokio") {
                build.args(["--features", "tokio"]);
            }
            let status = build.status().expect("build signal probe fixture");
            assert!(status.success(), "signal probe fixture build failed");
            let mut path = target_dir.join("debug").join("signal-probe");
            if cfg!(windows) {
                path.set_extension("exe");
            }
            path
        })
        .clone()
}

#[cfg(unix)]
fn spawn_probe(mode: &str, args: &[&str]) -> (Child, Receiver<String>) {
    spawn_probe_with_env(mode, args, &[])
}

#[cfg(unix)]
fn spawn_probe_with_env(
    mode: &str,
    args: &[&str],
    extra_env: &[(&str, &str)],
) -> (Child, Receiver<String>) {
    let mut command = Command::new(probe_path());
    command
        .env("COCONSOLE_SIGNAL_PROBE", mode)
        .envs(extra_env.iter().copied())
        .args(args);
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn signal probe");
    let (sender, receiver) = channel();
    forward(child.stdout.take(), sender.clone());
    forward(child.stderr.take(), sender);
    (child, receiver)
}

#[cfg(unix)]
fn forward<R: Read + Send + 'static>(stream: Option<R>, sender: Sender<String>) {
    std::thread::spawn(move || {
        if let Some(stream) = stream {
            for line in BufReader::new(stream).lines() {
                match line {
                    Ok(line) => {
                        if sender.send(line).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        }
    });
}

#[cfg(unix)]
fn await_line(receiver: &Receiver<String>, wanted: &str) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        match receiver.recv_timeout(Duration::from_millis(200)) {
            Ok(line) if line == wanted => return,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    panic!("probe never printed {wanted:?}");
}

#[cfg(unix)]
fn send_signal(child: &Child, signal: &str) {
    let status = Command::new("kill")
        .args([signal, &child.id().to_string()])
        .status()
        .expect("run kill");
    assert!(status.success(), "kill {signal} failed: {status}");
}

#[cfg(unix)]
fn await_exit(child: &mut Child) -> std::process::ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(status) = child.try_wait().expect("poll probe") {
            return status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            panic!("probe did not exit after signal");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(unix)]
fn drain(receiver: &Receiver<String>) -> String {
    let mut collected = String::new();
    while let Ok(line) = receiver.recv_timeout(Duration::from_millis(200)) {
        collected.push_str(&line);
        collected.push('\n');
    }
    collected
}

/// One live-signal round trip: ready line, real signal, cooperative
/// cancellation observed, probe's own error, exit 1.
#[cfg(unix)]
fn cancelled_by(mode: &str, signal: &str, args: &[&str]) {
    let (mut child, receiver) = spawn_probe(mode, args);
    await_line(&receiver, "ready");
    send_signal(&child, signal);
    let status = await_exit(&mut child);
    let output = drain(&receiver);
    assert_eq!(status.code(), Some(1), "probe output:\n{output}");
    assert!(
        output.contains("cancelled-observed"),
        "handler never observed cancellation:\n{output}"
    );
    assert!(
        output.contains("probe cancellation observed"),
        "probe error missing from output:\n{output}"
    );
}

#[cfg(unix)]
#[test]
fn sync_handler_is_cancelled_by_sigint() {
    cancelled_by("sync", "-INT", &[]);
}

#[cfg(unix)]
#[test]
fn sync_handler_is_cancelled_by_sigterm() {
    cancelled_by("sync", "-TERM", &[]);
}

#[cfg(unix)]
#[test]
fn sync_handler_is_cancelled_by_sighup() {
    cancelled_by("sync", "-HUP", &[]);
}

#[cfg(unix)]
#[test]
fn async_handler_wakes_on_sigint() {
    cancelled_by("async", "-INT", &[]);
}

#[cfg(unix)]
#[test]
fn async_handler_is_cancelled_by_sigterm() {
    cancelled_by("async", "-TERM", &[]);
}

#[cfg(unix)]
#[test]
fn command_tree_handler_is_cancelled_by_sigint() {
    cancelled_by("tree", "-INT", &["wait-sync"]);
}

#[cfg(all(unix, feature = "tokio"))]
#[test]
fn tokio_handler_is_cancelled_by_sigint() {
    cancelled_by("tokio", "-INT", &[]);
}

/// Without the opt-in no handler is installed: SIGINT keeps its default
/// disposition and terminates the probe (128+2 by signal, no exit code).
#[cfg(unix)]
#[test]
fn without_opt_in_sigint_uses_default_disposition() {
    use std::os::unix::process::ExitStatusExt;

    let (mut child, receiver) = spawn_probe("sync-nooptin", &[]);
    await_line(&receiver, "ready");
    send_signal(&child, "-INT");
    let status = await_exit(&mut child);
    let output = drain(&receiver);
    assert_eq!(status.signal(), Some(2), "probe output:\n{output}");
    assert!(
        !output.contains("cancelled-observed"),
        "no-opt-in probe must not observe cancellation:\n{output}"
    );
}

/// Graceful shutdown: a second signal delivered while the
/// finally hook is still finalizing is a repeated request — it must
/// not force termination. The hook stays active until this test
/// releases it after the second signal, then completes and the probe
/// exits 1 with its own cancellation error.
#[cfg(unix)]
#[test]
fn second_signal_during_finalization_never_forces_exit() {
    // Graceful shutdown (#213).
    let release =
        std::env::temp_dir().join(format!("coconsole-finally-release-{}", std::process::id()));
    let _ = std::fs::remove_file(&release);
    let release_value = release.to_string_lossy().into_owned();
    let (mut child, receiver) = spawn_probe_with_env(
        "shutdown-finally",
        &[],
        &[("COCONSOLE_FINALLY_RELEASE", &release_value)],
    );
    await_line(&receiver, "ready");
    send_signal(&child, "-INT");
    await_line(&receiver, "finally-started");
    send_signal(&child, "-TERM");
    // Give the child's signal handler a moment to run, then release
    // finalization: completion is ordered after the second signal.
    std::thread::sleep(Duration::from_millis(50));
    std::fs::write(&release, b"release").expect("create finally release file");
    let status = await_exit(&mut child);
    let _ = std::fs::remove_file(&release);
    let output = drain(&receiver);
    assert_eq!(status.code(), Some(1), "probe output:\n{output}");
    assert!(
        output.contains("finally-completed"),
        "finally hook was interrupted:\n{output}"
    );
    assert!(
        output.contains("probe cancellation observed"),
        "probe error missing from output:\n{output}"
    );
}

/// Persistent applications: the probe's `main` owns a
/// consumer loop over repeated `try_run_with_args` invocations of
/// one `signals()`-opted-in application. Two fast ticks complete on
/// that same instance; the signal then lands inside the waiting
/// iteration, cancels it cooperatively, and the consumer loop
/// stops with the iteration's failure (exit 1) instead of invoking
/// again.
#[cfg(unix)]
#[test]
fn signal_cancels_the_waiting_iteration_of_a_consumer_loop() {
    // Persistent applications (#214).
    let (mut child, receiver) = spawn_probe("persistent", &[]);
    await_line(&receiver, "tick-a");
    await_line(&receiver, "tick-b");
    await_line(&receiver, "waiting");
    send_signal(&child, "-INT");
    let status = await_exit(&mut child);
    let output = drain(&receiver);
    assert_eq!(status.code(), Some(1), "probe output:\n{output}");
    assert!(
        output.contains("cancelled-observed"),
        "waiting iteration never observed cancellation:\n{output}"
    );
    assert!(
        output.contains("loop-stopped"),
        "consumer loop did not stop after the cancelled iteration:\n{output}"
    );
}
