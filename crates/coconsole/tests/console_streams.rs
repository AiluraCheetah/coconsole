//! Slice A (Stage 06): injected stdin is read through `Console` without
//! touching process globals. Later Slice A substages (06.02-06.07) extend
//! this target; `text_output` remains the regression target for prior text
//! behaviour only.

use std::{
    collections::VecDeque,
    io::{self, Cursor},
};

use coconsole::{Console, ConsoleInput};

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
