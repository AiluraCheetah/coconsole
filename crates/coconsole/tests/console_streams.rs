//! Slice A (Stage 06): injected stdin/stdout/stderr run through
//! `Console` without touching process globals (06.01 stdin; 06.03
//! stream roles and the shared harness timeout). Later Slice A
//! substages (06.05-06.07) extend this target; `text_output` remains
//! the regression target for prior text behaviour only.

use std::{
    collections::VecDeque,
    io::{self, BufReader, Cursor, Write},
    time::Duration,
};

use coconsole::{Console, ConsoleInput, Streams};
use coconsole_test_support::{BlockingReader, SharedBuffer, complete_within};

/// A source that is not a `std::io::BufRead`: it proves the input
/// interface stands on its own instead of merely aliasing std streams.
struct Lines {
    lines: VecDeque<String>,
}

impl Lines {
    fn new(lines: &[&str]) -> Self {
        Self {
            lines: lines.iter().map(|line| (*line).to_owned()).collect(),
        }
    }
}

impl ConsoleInput for Lines {
    fn read_line(&mut self, buf: &mut String) -> io::Result<usize> {
        let Some(line) = self.lines.pop_front() else {
            return Ok(0);
        };
        buf.push_str(&line);
        Ok(line.len())
    }
}

/// Always fails, to pin that injected I/O errors reach the caller.
struct Failing;

impl ConsoleInput for Failing {
    fn read_line(&mut self, _buf: &mut String) -> io::Result<usize> {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "injected read failure",
        ))
    }
}

#[test]
fn read_line_consumes_injected_stdin_line_by_line_until_eof() {
    let mut console = Console::with_input(Cursor::new(b"first\nsecond\n".to_vec()));

    let mut line = String::new();
    assert_eq!(console.read_line(&mut line).unwrap(), 6);
    assert_eq!(line, "first\n");

    line.clear();
    assert_eq!(console.read_line(&mut line).unwrap(), 7);
    assert_eq!(line, "second\n");

    // EOF is a zero-byte success that appends nothing, matching std.
    assert_eq!(console.read_line(&mut line).unwrap(), 0);
    assert_eq!(line, "second\n");
}

#[test]
fn read_line_appends_to_the_caller_buffer_like_std() {
    let mut console = Console::with_input(Cursor::new(b"hello\n".to_vec()));

    let mut buf = String::from("prefix:");
    assert_eq!(console.read_line(&mut buf).unwrap(), 6);
    assert_eq!(buf, "prefix:hello\n");
}

#[test]
fn a_custom_console_input_source_needs_no_bufread() {
    let mut console = Console::with_input(Lines::new(&["alpha", "beta\n"]));

    let mut line = String::new();
    assert_eq!(console.read_line(&mut line).unwrap(), 5);
    assert_eq!(line, "alpha");

    line.clear();
    assert_eq!(console.read_line(&mut line).unwrap(), 5);
    assert_eq!(line, "beta\n");

    assert_eq!(console.read_line(&mut line).unwrap(), 0);
}

#[test]
fn injected_read_failures_propagate_the_io_error_unchanged() {
    let mut console = Console::with_input(Failing);

    let mut line = String::new();
    let error = console.read_line(&mut line).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert!(error.to_string().contains("injected read failure"));
}

#[test]
fn invalid_utf8_from_an_injected_stream_is_an_io_error() {
    let mut console = Console::with_input(Cursor::new(vec![0xFF, b'\n']));

    let mut line = String::new();
    let error = console.read_line(&mut line).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn the_default_console_is_constructible_without_reading() {
    // Construction alone must not read (or block on) process stdin; the
    // injected-stream cases above are how reads are tested.
    let _ = Console::new();
    let _ = Console::default();
}

#[test]
fn console_is_send_so_it_can_be_owned_across_await_points() {
    fn assert_send<T: Send>() {}
    assert_send::<Console>();
}

/// Always fails, to pin that injected output errors reach the caller.
struct FailingWriter;

impl Write for FailingWriter {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "injected write failure",
        ))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn injected_streams_keep_the_three_roles_separate() {
    let stdout = SharedBuffer::new();
    let stderr = SharedBuffer::new();
    let mut console = Console::with_streams(Streams::new(
        Cursor::new(b"in\n".to_vec()),
        stdout.clone(),
        stderr.clone(),
    ));

    let mut line = String::new();
    assert_eq!(console.read_line(&mut line).unwrap(), 3);
    assert_eq!(line, "in\n");

    console.write_stdout(b"out\n").unwrap();
    assert_eq!(stdout.text(), "out\n");
    assert_eq!(stderr.text(), "");

    console.write_stderr(b"err\n").unwrap();
    assert_eq!(stderr.text(), "err\n");
    assert_eq!(stdout.text(), "out\n");
}

#[test]
fn injected_stdout_write_failures_propagate_the_io_error_unchanged() {
    let mut console = Console::with_streams(Streams::new(
        Cursor::new(Vec::new()),
        FailingWriter,
        Vec::new(),
    ));

    let error = console.write_stdout(b"out\n").unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert!(error.to_string().contains("injected write failure"));
}

#[test]
fn injected_stderr_write_failures_propagate_the_io_error_unchanged() {
    let mut console = Console::with_streams(Streams::new(
        Cursor::new(Vec::new()),
        Vec::new(),
        FailingWriter,
    ));

    let error = console.write_stderr(b"err\n").unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert!(error.to_string().contains("injected write failure"));
}

#[test]
fn process_streams_are_constructible_without_touching_them() {
    // Binding the process roles must not read or write anything; reads
    // and writes happen only through the call the consumer makes.
    let _ = Streams::process();
    let _ = Console::with_streams(Streams::process());
}

#[test]
fn a_ready_read_completes_within_the_harness_timeout() {
    let line = complete_within(Duration::from_secs(5), || {
        let mut console = Console::with_input(Cursor::new(b"ready\n".to_vec()));
        let mut buf = String::new();
        console.read_line(&mut buf).unwrap();
        buf
    });
    assert_eq!(line, Some("ready\n".to_owned()));
}

#[test]
fn a_blocked_read_does_not_complete_within_the_harness_timeout() {
    // An open pipe with no data: the read blocks (D31) and the harness
    // timeout is what bounds the case instead of hanging the suite —
    // the pattern the 06.15 noninteractive cases will use.
    let line = complete_within(Duration::from_millis(250), || {
        let mut console = Console::with_input(BufReader::new(BlockingReader::new()));
        let mut buf = String::new();
        let _ = console.read_line(&mut buf);
        buf
    });
    assert_eq!(line, None);
}

#[test]
#[should_panic(expected = "panicked or exited without sending")]
fn a_panicked_worker_is_not_mistaken_for_a_timeout() {
    // A worker that panics on the very call a timeout assertion is
    // bounding must fail loudly, not surface as the same `None` a
    // genuine deadline produces.
    let _ = complete_within(Duration::from_secs(5), || panic!("worker boom"));
}
