//! Slice D (Stage 06, 06.15 / #25): noninteractive reads and the
//! stdin read path, proven through injected streams and the shared
//! `coconsole-test-support` harness — never process globals.
//!
//! Decided precedence (D30/D31/D44, maintainer decision of
//! 2026-12-11): a caller-supplied noninteractive `Console` fails
//! closed with the classified unavailable-input outcome before any
//! read is attempted; an interactive `Console` reads may block and
//! only the harness enforces timeouts; EOF stays the std `Ok(0)`
//! success on the interactive path. The machine-mode cell lands
//! behind the #20 seam after that issue merges; this slice stages
//! the caller-flag cell only.

use std::{
    io::{self, BufReader, Cursor},
    time::Duration,
};

use coconsole::{Console, Streams, TerminalCapabilities, TerminalEnvironment};
use coconsole_test_support::{BlockingReader, SharedBuffer, complete_within};

/// The fixed classified message for a read attempted without
/// available input (pinned literally, per the 2026-12-11 decision).
const INPUT_UNAVAILABLE_MESSAGE: &str = "input unavailable: noninteractive mode";

fn injected_console(input: Cursor<Vec<u8>>) -> Console {
    Console::with_streams(Streams::new(
        input,
        SharedBuffer::new(),
        SharedBuffer::new(),
    ))
}

fn nonterminal_console(input: Cursor<Vec<u8>>) -> Console {
    Console::with_streams_and_terminal_capabilities(
        Streams::new(input, SharedBuffer::new(), SharedBuffer::new()),
        TerminalCapabilities::new(false, false, false, TerminalEnvironment::default()),
    )
}

#[test]
fn pipe_with_data_reads_line_by_line_then_eof_when_interactive() {
    let console = injected_console(Cursor::new(b"first\nsecond\n".to_vec()));

    let mut line = String::new();
    assert_eq!(console.read_line(&mut line).unwrap(), 6);
    assert_eq!(line, "first\n");

    line.clear();
    assert_eq!(console.read_line(&mut line).unwrap(), 7);
    assert_eq!(line, "second\n");

    // EOF on the interactive path stays the std success: 0 bytes.
    line.clear();
    assert_eq!(console.read_line(&mut line).unwrap(), 0);
    assert_eq!(line, "");
}

#[test]
fn pipe_at_eof_terminates_within_the_harness_timeout_when_interactive() {
    let result = complete_within(Duration::from_secs(5), || {
        let console = injected_console(Cursor::new(Vec::new()));
        let mut buf = String::from("prefix:");
        console
            .read_line(&mut buf)
            .map(|read| (read, buf))
            .map_err(|error| (error.kind(), error.to_string()))
    });
    assert_eq!(result, Some(Ok((0, "prefix:".to_owned()))));
    // (error side of that result is pinned by the cases below)
}

#[test]
fn open_pipe_without_data_blocks_only_under_the_harness_timeout() {
    // D31: an interactive read may block; the harness, not the code
    // under test, bounds the case so the suite cannot hang.
    let result = complete_within(Duration::from_millis(250), || {
        let console = Console::with_input(BufReader::new(BlockingReader::new()));
        let mut buf = String::new();
        let _ = console.read_line(&mut buf);
        buf
    });
    assert_eq!(result, None);
}

#[test]
fn caller_interactivity_wins_over_a_nonterminal_snapshot() {
    // D30: detection never overrides the caller. A pipe (nonterminal
    // stdin snapshot) with an interactive caller still reads.
    let console = nonterminal_console(Cursor::new(b"piped\n".to_vec()));

    let mut line = String::new();
    assert_eq!(console.read_line(&mut line).unwrap(), 6);
    assert_eq!(line, "piped\n");
}

#[test]
fn noninteractive_read_returns_the_classified_unavailable_error() {
    let console = injected_console(Cursor::new(b"data\n".to_vec())).with_interactive(false);

    let mut buf = String::from("keep");
    let error = console.read_line(&mut buf).unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::Unsupported);
    assert_eq!(error.to_string(), INPUT_UNAVAILABLE_MESSAGE);
    // The gate fires before reading: nothing appended, nothing read.
    assert_eq!(buf, "keep");
}

#[test]
fn noninteractive_read_at_eof_returns_the_classified_error_not_zero() {
    // The gate precedes the read path, so even an at-EOF source
    // yields the classified outcome instead of the interactive Ok(0).
    let console = injected_console(Cursor::new(Vec::new())).with_interactive(false);

    let mut buf = String::new();
    let error = console.read_line(&mut buf).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Unsupported);
    assert_eq!(error.to_string(), INPUT_UNAVAILABLE_MESSAGE);
    assert_eq!(buf, "");
}

#[test]
fn noninteractive_read_never_blocks_on_an_open_pipe() {
    // The gate fires before the blocking source is touched, so the
    // classified outcome completes well within the harness bound.
    let result = complete_within(Duration::from_secs(5), || {
        let console =
            Console::with_input(BufReader::new(BlockingReader::new())).with_interactive(false);
        let mut buf = String::new();
        console
            .read_line(&mut buf)
            .map_err(|error| (error.kind(), error.to_string()))
    });
    assert_eq!(
        result,
        Some(Err((
            io::ErrorKind::Unsupported,
            INPUT_UNAVAILABLE_MESSAGE.to_owned()
        )))
    );
}

#[test]
fn a_refused_noninteractive_read_consumes_no_input() {
    // The derivation shares the same locked streams: after the
    // classified refusal, an interactive derivation still sees the
    // bytes the refusal never touched.
    let console = injected_console(Cursor::new(b"ready\n".to_vec())).with_interactive(false);

    let mut buf = String::new();
    assert_eq!(
        console.read_line(&mut buf).unwrap_err().kind(),
        io::ErrorKind::Unsupported
    );

    let mut line = String::new();
    assert_eq!(
        console.with_interactive(true).read_line(&mut line).unwrap(),
        6
    );
    assert_eq!(line, "ready\n");
}

#[test]
fn consoles_are_interactive_by_default_until_the_caller_says_otherwise() {
    let console = injected_console(Cursor::new(b"hi\n".to_vec()));
    assert!(console.interactive());

    let noninteractive = console.clone().with_interactive(false);
    assert!(!noninteractive.interactive());
    // Derivation shares the original: the source facade is unchanged.
    assert!(console.interactive());

    let mut line = String::new();
    assert_eq!(console.read_line(&mut line).unwrap(), 3);
    assert_eq!(line, "hi\n");
}
