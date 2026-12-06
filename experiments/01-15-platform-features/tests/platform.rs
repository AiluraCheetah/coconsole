use std::{
    ffi::OsStr,
    fs,
    process::{Command, Stdio},
};

fn probe() -> Command {
    Command::new(env!("CARGO_BIN_EXE_poc-01-15-platform-features"))
}

fn check_path(name: &OsStr) {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join(name);
    fs::write(&path, b"platform fixture").unwrap();
    check_existing_path(&path);
}

fn check_existing_path(path: &std::path::Path) {
    let output = probe().arg("path").arg(path).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"platform fixture");
}

#[test]
fn unicode_path_and_argument() {
    // Unicode and spaces must survive both argv and path handling.
    check_path(OsStr::new("ação-漢字-🦀 with space"));
}

#[cfg(unix)]
#[test]
fn non_utf8_unix_path_and_argument() {
    // On Unix, non-UTF-8 bytes must survive path and argv boundaries unchanged.
    use std::os::unix::ffi::OsStrExt;
    let bytes = b"file-\xff";
    let name = OsStr::from_bytes(bytes);
    let output = probe().arg("arg-bytes").arg(name).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        output.stdout, bytes,
        "argv must preserve the original bytes"
    );

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join(name);
    match fs::write(&path, b"platform fixture") {
        Ok(()) => check_existing_path(&path),
        // macOS/APFS can reject this byte sequence as a pathname even though argv preserves it.
        #[cfg(target_os = "macos")]
        Err(error) if error.raw_os_error() == Some(libc::EILSEQ) => {
            assert!(!path.exists(), "a rejected filename must not create a file");
            let result = probe().arg("path").arg(&path).output().unwrap();
            assert_eq!(result.status.code(), Some(1));
            assert!(result.stdout.is_empty());
            assert!(
                !result.stderr.is_empty(),
                "the path error must remain observable"
            );
        }
        Err(error) => panic!("unexpected filesystem behavior for a non-UTF-8 path: {error}"),
    }
}

#[cfg(windows)]
#[test]
fn windows_os_string_preserves_non_scalar_utf16_in_memory() {
    // On Windows, retain unpaired UTF-16 in OsString without converting it to Unicode text.
    use std::{
        ffi::OsString,
        os::windows::ffi::{OsStrExt, OsStringExt},
    };
    let raw = [0x0061, 0xd800, 0x0062];
    let value = OsString::from_wide(&raw);
    assert_eq!(value.encode_wide().collect::<Vec<_>>(), raw);
    assert!(value.to_str().is_none());
    // No claim is made that an arbitrary filesystem accepts this as a path.
}

#[test]
fn explicit_exit_codes_survive_child_process_boundary() {
    // Assert the actual child exit status rather than inferring it from printed output.
    assert_eq!(
        probe().args(["exit", "42"]).status().unwrap().code(),
        Some(42)
    );
    assert_eq!(
        probe().args(["exit", "invalid"]).status().unwrap().code(),
        Some(2)
    );
}

#[test]
fn early_pipe_close_returns_explicit_code() {
    // Close the pipe early to exercise the fixture's explicit broken-pipe status.
    let mut child = probe().arg("pipe").stdout(Stdio::piped()).spawn().unwrap();
    drop(child.stdout.take());
    assert_eq!(child.wait().unwrap().code(), Some(74));
}

#[cfg(feature = "locks")]
#[test]
fn advisory_file_lock_contends_across_processes() {
    // Hold the lock in another process so the test checks OS contention, not a local guard.
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("lock");
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    fs2::FileExt::lock_exclusive(&file).unwrap();
    let retry = || {
        probe()
            .arg("lock-check")
            .arg(&path)
            .status()
            .unwrap()
            .code()
    };
    assert_eq!(retry(), Some(75));
    fs2::FileExt::unlock(&file).unwrap();
    assert_eq!(retry(), Some(0));
}

#[cfg(all(unix, feature = "signals"))]
#[test]
fn real_sigint_after_handler_ready() {
    // Wait for handler readiness before sending SIGINT to exercise installed cancellation.
    use std::io::{BufRead, BufReader};
    let mut child = probe()
        .arg("signal")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert_eq!(line.trim_end(), "ready");
    assert!(
        Command::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .unwrap()
            .success()
    );
    line.clear();
    reader.read_line(&mut line).unwrap();
    assert_eq!(line.trim_end(), "interrupted");
    assert!(child.wait().unwrap().success());
}

#[cfg(all(windows, feature = "signals"))]
#[test]
fn windows_console_handler_registration_only() {
    // Without a guaranteed Windows console, verify registration but not event delivery.
    let output = probe().args(["signal", "register-only"]).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim_end(),
        "ready"
    );
}
