//! The real OS broken-pipe case (06.17, #27, S4): not a synthetic
//! writer. The write end of a real pipe whose reader has exited
//! fails with EPIPE, and the matrix maps it to 141 with the stdout
//! write diagnostic. Unix only: Windows pipe semantics differ and
//! its matrix rows are covered by the synthetic-sink `ErrorKind`
//! cases in `output_failures` on that CI leg.

#![cfg(unix)]

use std::process::{Command, ExitCode, Stdio};

use coconsole::__internal::{CommandOutcome, render_text};

#[test]
fn real_closed_pipe_broken_pipe_maps_to_141() {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg("exit 0")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn sh");
    let mut pipe = child.stdin.take().expect("piped stdin");
    assert!(child.wait().expect("wait for sh").success());

    let mut stderr: Vec<u8> = Vec::new();
    let status = render_text(
        CommandOutcome::Success("payload\n".to_string()),
        &mut pipe,
        &mut stderr,
    );
    assert_eq!(
        status,
        ExitCode::from(141),
        "stderr: {}",
        String::from_utf8_lossy(&stderr)
    );
    let line = String::from_utf8(stderr).unwrap();
    assert!(
        line.starts_with("could not write command result to stdout: "),
        "{line}"
    );
    assert!(
        line.contains("Broken pipe") || line.contains("broken pipe"),
        "{line}"
    );
}
