//! Slice A (Stage 06): injected stdin/stdout/stderr run through
//! `Console` without touching process globals (06.01 stdin; 06.03
//! stream roles and the shared harness timeout; 06.04 per-stream
//! locks; 06.05 text messages). Later Slice A substages (06.06-06.07)
//! extend this target; `text_output` remains the regression target
//! for prior text behaviour only.

use std::{
    collections::VecDeque,
    io::{self, BufReader, Cursor, Write},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

use coconsole::{Console, ConsoleInput, MessageLevel, Streams};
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
    let console = Console::with_input(Cursor::new(b"first\nsecond\n".to_vec()));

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
    let console = Console::with_input(Cursor::new(b"hello\n".to_vec()));

    let mut buf = String::from("prefix:");
    assert_eq!(console.read_line(&mut buf).unwrap(), 6);
    assert_eq!(buf, "prefix:hello\n");
}

#[test]
fn a_custom_console_input_source_needs_no_bufread() {
    let console = Console::with_input(Lines::new(&["alpha", "beta\n"]));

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
    let console = Console::with_input(Failing);

    let mut line = String::new();
    let error = console.read_line(&mut line).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert!(error.to_string().contains("injected read failure"));
}

#[test]
fn invalid_utf8_from_an_injected_stream_is_an_io_error() {
    let console = Console::with_input(Cursor::new(vec![0xFF, b'\n']));

    let mut line = String::new();
    let error = console.read_line(&mut line).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn an_injected_console_is_constructible_without_reading() {
    // Construction alone must not read (or block on) stdin; the
    // injected-stream cases above are how reads are tested.
    // Injected streams, not `Console::new()`: composing a
    // process-owned console may activate Windows VT (D35), and
    // this suite must never mutate the runner's real console mode.
    let _ = Console::with_streams(Streams::new(
        Cursor::new(Vec::new()),
        Vec::<u8>::new(),
        Vec::<u8>::new(),
    ));
}

#[cfg(not(windows))]
#[test]
fn the_default_console_is_constructible_without_reading() {
    // Construction alone must not read (or block on) process stdin;
    // reading happens only through an explicit `read_line` call.
    // Non-Windows only: on Windows, composing a process-owned
    // console may activate VT (D35), and this suite never mutates
    // the runner's real console mode.
    let _ = Console::new();
    let _ = Console::default();
}

#[test]
fn console_is_send_so_it_can_be_owned_across_await_points() {
    fn assert_send<T: Send>() {}
    assert_send::<Console>();
}

#[test]
fn console_is_cloneable_and_shared_without_mutation() {
    fn assert_sync<T: Sync>() {}
    assert_sync::<Console>();

    let stdout = SharedBuffer::new();
    let console = Console::with_streams(Streams::new(
        Cursor::new(Vec::new()),
        stdout.clone(),
        Vec::new(),
    ));
    let shared = console.clone();
    shared.write_stdout(b"shared\n").unwrap();
    assert_eq!(stdout.text(), "shared\n");
}

#[test]
fn facade_owns_the_capability_snapshot_with_first_boundary_wins() {
    use coconsole::{Availability, Capability, CapabilityBoundary};

    let console = Console::with_streams_and_capabilities(
        Streams::new(Cursor::new(Vec::new()), Vec::<u8>::new(), Vec::<u8>::new()),
        vec![
            CapabilityBoundary::new(Capability::Json, Availability::Unavailable),
            CapabilityBoundary::new(Capability::Json, Availability::Available),
        ],
    );

    assert_eq!(console.capabilities().len(), 2);
    assert_eq!(
        console.capability(Capability::Json),
        Some(Availability::Unavailable)
    );
    assert_eq!(console.capability(Capability::Configuration), None);
}

#[test]
fn with_streams_facade_has_an_empty_capability_snapshot() {
    use coconsole::Capability;

    let console = Console::with_streams(Streams::new(
        Cursor::new(Vec::new()),
        Vec::<u8>::new(),
        Vec::<u8>::new(),
    ));

    assert!(console.capabilities().is_empty());
    assert_eq!(console.capability(Capability::Async), None);
}

#[test]
fn terminal_capabilities_inject_true_and_false_per_stream_role() {
    use coconsole::TerminalCapabilities;

    let capabilities = TerminalCapabilities::new(true, false, true, Default::default());

    assert!(capabilities.stdin_is_terminal());
    assert!(!capabilities.stdout_is_terminal());
    assert!(capabilities.stderr_is_terminal());
}

#[test]
fn terminal_environment_values_are_carried_as_supplied() {
    use coconsole::{TerminalCapabilities, TerminalEnvironment};

    let environment = TerminalEnvironment::new(
        Some(String::new()),
        Some("xterm-256color".to_owned()),
        Some("0".to_owned()),
        None,
        Some("2".to_owned()),
    );
    let capabilities = TerminalCapabilities::new(false, false, false, environment);

    let environment = capabilities.environment();
    // An empty NO_COLOR is present, not absent: presence carries meaning.
    assert_eq!(environment.no_color(), Some(""));
    assert_eq!(environment.term(), Some("xterm-256color"));
    assert_eq!(environment.clicolor(), Some("0"));
    assert_eq!(environment.clicolor_force(), None);
    assert_eq!(environment.force_color(), Some("2"));
}

#[test]
fn console_carries_the_injected_terminal_snapshot() {
    use coconsole::TerminalCapabilities;

    let snapshot = TerminalCapabilities::new(true, true, false, Default::default());
    let console = Console::with_streams_and_terminal_capabilities(
        Streams::new(Cursor::new(Vec::new()), Vec::<u8>::new(), Vec::<u8>::new()),
        snapshot.clone(),
    );

    assert_eq!(console.terminal_capabilities(), &snapshot);
    // Clones share the snapshot owned behind the facade.
    assert_eq!(console.clone().terminal_capabilities(), &snapshot);
}

#[test]
fn with_streams_facade_has_a_nonterminal_default_terminal_snapshot() {
    use coconsole::TerminalCapabilities;

    let console = Console::with_streams(Streams::new(
        Cursor::new(Vec::new()),
        Vec::<u8>::new(),
        Vec::<u8>::new(),
    ));

    assert_eq!(
        console.terminal_capabilities(),
        &TerminalCapabilities::default()
    );
    assert!(!console.terminal_capabilities().stdout_is_terminal());
}

#[test]
fn process_terminal_capabilities_are_computed_without_touching_the_streams() {
    use coconsole::TerminalCapabilities;

    // The values depend on the host terminal and environment, so this
    // pins only that composition-root detection is constructible and
    // queryable without reading or writing a stream; injected
    // true/false is pinned by the cases above.
    let capabilities = TerminalCapabilities::process();
    let _ = (
        capabilities.stdin_is_terminal(),
        capabilities.stdout_is_terminal(),
        capabilities.stderr_is_terminal(),
        capabilities.environment().term(),
    );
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
    let console = Console::with_streams(Streams::new(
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
    let console = Console::with_streams(Streams::new(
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
    let console = Console::with_streams(Streams::new(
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
    // Binding only — no `Console` is composed over the process
    // streams here, because composition can activate Windows VT
    // (D35) and this suite never mutates the real console mode.
    let _ = Streams::process();
}

#[test]
fn a_ready_read_completes_within_the_harness_timeout() {
    let line = complete_within(Duration::from_secs(5), || {
        let console = Console::with_input(Cursor::new(b"ready\n".to_vec()));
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
        let console = Console::with_input(BufReader::new(BlockingReader::new()));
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

/// Builds a `Console` over injected streams and returns the handles
/// the test keeps to observe the stdout/stderr roles separately.
fn injected_console() -> (Console, SharedBuffer, SharedBuffer) {
    let stdout = SharedBuffer::new();
    let stderr = SharedBuffer::new();
    let console = Console::with_streams(Streams::new(
        Cursor::new(Vec::new()),
        stdout.clone(),
        stderr.clone(),
    ));
    (console, stdout, stderr)
}

// Text messages (06.05, #14): every level is a diagnostic, so in text
// mode info, warning and error all route to stderr — never stdout,
// which is reserved for primary results — and stdout stays empty.

#[test]
fn info_messages_route_to_stderr_not_stdout() {
    let (console, stdout, stderr) = injected_console();

    console.info("ready").unwrap();

    assert_eq!(stderr.text(), "ready\n");
    assert_eq!(stdout.text(), "");
}

#[test]
fn warning_messages_route_to_stderr_not_stdout() {
    let (console, stdout, stderr) = injected_console();

    console.warning("careful").unwrap();

    assert_eq!(stderr.text(), "careful\n");
    assert_eq!(stdout.text(), "");
}

#[test]
fn error_messages_route_to_stderr_not_stdout() {
    let (console, stdout, stderr) = injected_console();

    console.error("boom").unwrap();

    assert_eq!(stderr.text(), "boom\n");
    assert_eq!(stdout.text(), "");
}

#[test]
fn the_level_entry_point_routes_every_level_to_stderr() {
    let (console, stdout, stderr) = injected_console();

    console.message(MessageLevel::Info, "note").unwrap();
    console.message(MessageLevel::Warning, "heads up").unwrap();
    console.message(MessageLevel::Error, "broken").unwrap();

    assert_eq!(stderr.text(), "note\nheads up\nbroken\n");
    assert_eq!(stdout.text(), "");
}

// Message termination (06.05 owns it): a message ends with exactly
// one `\n` — added when missing, never doubled when present.

#[test]
fn a_message_without_a_newline_is_terminated_once() {
    let (console, _stdout, stderr) = injected_console();

    console.info("ready").unwrap();

    assert_eq!(stderr.text(), "ready\n");
}

#[test]
fn a_message_with_a_newline_is_not_terminated_twice() {
    let (console, _stdout, stderr) = injected_console();

    console.warning("careful\n").unwrap();

    assert_eq!(stderr.text(), "careful\n");
}

#[test]
fn interior_newlines_survive_and_only_the_end_is_terminated() {
    let (console, _stdout, stderr) = injected_console();

    console.error("failed\ncause").unwrap();

    assert_eq!(stderr.text(), "failed\ncause\n");
}

#[test]
fn an_empty_message_is_a_single_newline() {
    // The same policy the pipeline applies to an empty primary or
    // secondary diagnostic: one terminated (blank) line, never silence
    // that would leave the next output sharing the line.
    let (console, stdout, stderr) = injected_console();

    console.info("").unwrap();

    assert_eq!(stderr.text(), "\n");
    assert_eq!(stdout.text(), "");
}

#[test]
fn message_write_failures_propagate_the_io_error_unchanged() {
    let console = Console::with_streams(Streams::new(
        Cursor::new(Vec::new()),
        Vec::new(),
        FailingWriter,
    ));

    let error = console.error("boom").unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert!(error.to_string().contains("injected write failure"));
}

/// Sink that hands out partial writes and yields between them, so
/// two writers sharing one stream would interleave their bytes if
/// the facade did not serialize whole calls.
struct SlowWriter {
    buffer: Arc<Mutex<Vec<u8>>>,
}

impl Write for SlowWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let end = buf.len().min(8);
        self.buffer.lock().unwrap().extend_from_slice(&buf[..end]);
        std::thread::yield_now();
        Ok(end)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn interleaved_stdout_writes_stay_contiguous_under_the_per_stream_lock() {
    let buffer = Arc::new(Mutex::new(Vec::new()));
    let console = Console::with_streams(Streams::new(
        Cursor::new(Vec::new()),
        SlowWriter {
            buffer: Arc::clone(&buffer),
        },
        Vec::new(),
    ));

    std::thread::scope(|scope| {
        for &tag in b"AB" {
            let console = console.clone();
            scope.spawn(move || {
                let chunk = [tag; 64];
                for _ in 0..10 {
                    console.write_stdout(&chunk).unwrap();
                }
            });
        }
    });

    let bytes = buffer.lock().unwrap();
    assert_eq!(bytes.len(), 20 * 64);
    for block in bytes.chunks(64) {
        assert!(
            block.iter().all(|byte| *byte == block[0]),
            "stdout block interleaved at {block:?}"
        );
    }
    assert_eq!(bytes.iter().filter(|byte| **byte == b'A').count(), 640);
    assert_eq!(bytes.iter().filter(|byte| **byte == b'B').count(), 640);
}

#[derive(Default)]
struct GateState {
    entered: bool,
    released: bool,
}

/// Sink whose first write parks until the test releases the gate,
/// holding the facade's stdout lock while parked.
struct GatedWriter {
    buffer: Arc<Mutex<Vec<u8>>>,
    gate: Arc<(Mutex<GateState>, Condvar)>,
}

impl Write for GatedWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        {
            let (lock, notify) = &*self.gate;
            let mut state = lock.lock().unwrap();
            state.entered = true;
            notify.notify_all();
            // Bounded: if the test driver dies before releasing, this
            // write proceeds after the deadline so `thread::scope`
            // can join and the suite fails instead of hanging.
            let deadline = Instant::now() + Duration::from_secs(10);
            while !state.released {
                let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                    break;
                };
                state = notify.wait_timeout(state, remaining).unwrap().0;
            }
        }
        self.buffer.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn blocked_stdout_write_does_not_block_stderr() {
    let stdout = Arc::new(Mutex::new(Vec::new()));
    let stderr = SharedBuffer::new();
    let gate = Arc::new((Mutex::new(GateState::default()), Condvar::new()));
    let console = Console::with_streams(Streams::new(
        Cursor::new(Vec::new()),
        GatedWriter {
            buffer: Arc::clone(&stdout),
            gate: Arc::clone(&gate),
        },
        stderr.clone(),
    ));

    std::thread::scope(|scope| {
        let blocked = console.clone();
        let handle = scope.spawn(move || blocked.write_stdout(b"blocked-out").unwrap());

        // Bounded wait: a writer that never parks must fail the test,
        // not park the suite.
        {
            let (lock, notify) = &*gate;
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut state = lock.lock().unwrap();
            while !state.entered {
                let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                    panic!("gated stdout writer never entered its write");
                };
                let (next, timeout) = notify.wait_timeout(state, remaining).unwrap();
                state = next;
                assert!(
                    !timeout.timed_out() || state.entered,
                    "gated stdout writer never entered its write"
                );
            }
        }

        // stdout holds its role lock and stays parked; the stderr
        // role is independent, so this completes well within bound.
        let free = console.clone();
        let completed = complete_within(Duration::from_secs(5), move || {
            free.write_stderr(b"free-err\n").unwrap();
        });

        // Release and join BEFORE asserting: if the stderr write timed
        // out, the assertion below must fail the test, not leave the
        // scoped writer parked forever.
        {
            let (lock, notify) = &*gate;
            lock.lock().unwrap().released = true;
            notify.notify_all();
        }
        handle.join().unwrap();
        assert_eq!(completed, Some(()));
    });

    assert_eq!(
        String::from_utf8(stdout.lock().unwrap().clone()).unwrap(),
        "blocked-out"
    );
    assert_eq!(stderr.text(), "free-err\n");
}

// ANSI styling (06.07, #16): the D34 precedence — machine >
// CLICOLOR_FORCE/FORCE_COLOR > explicit override > NO_COLOR >
// CLICOLOR/TERM > stream capability — decided from the injected
// 06.06 snapshot plus the facade-local ColorChoice. Every case
// runs over injected streams, so real console mode is never
// touched (D35); the Windows VT gate itself is pinned in the
// console unit tests.

fn styling_env(
    no_color: Option<&str>,
    term: Option<&str>,
    clicolor: Option<&str>,
    clicolor_force: Option<&str>,
    force_color: Option<&str>,
) -> coconsole::TerminalEnvironment {
    coconsole::TerminalEnvironment::new(
        no_color.map(str::to_owned),
        term.map(str::to_owned),
        clicolor.map(str::to_owned),
        clicolor_force.map(str::to_owned),
        force_color.map(str::to_owned),
    )
}

/// Builds a `Console` over injected streams with a fully supplied
/// terminal snapshot and styling choice, returning the observable
/// stdout/stderr roles.
fn styled_console(
    stdin_is_terminal: bool,
    stdout_is_terminal: bool,
    stderr_is_terminal: bool,
    environment: coconsole::TerminalEnvironment,
    choice: coconsole::ColorChoice,
) -> (Console, SharedBuffer, SharedBuffer) {
    let stdout = SharedBuffer::new();
    let stderr = SharedBuffer::new();
    let console = Console::with_streams_and_terminal_capabilities(
        Streams::new(Cursor::new(Vec::new()), stdout.clone(), stderr.clone()),
        coconsole::TerminalCapabilities::new(
            stdin_is_terminal,
            stdout_is_terminal,
            stderr_is_terminal,
            environment,
        ),
    )
    .with_color_choice(choice);
    (console, stdout, stderr)
}

#[test]
fn messages_are_styled_by_level_when_stderr_is_a_terminal() {
    let (console, stdout, stderr) = styled_console(
        false,
        true,
        true,
        styling_env(None, Some("xterm-256color"), None, None, None),
        coconsole::ColorChoice::Auto,
    );

    console.info("ready").unwrap();
    console.warning("careful").unwrap();
    console.error("boom").unwrap();

    assert_eq!(
        stderr.text(),
        "\x1b[36mready\x1b[0m\n\x1b[33mcareful\x1b[0m\n\x1b[31mboom\x1b[0m\n"
    );
    assert_eq!(stdout.text(), "");
}

#[test]
fn messages_are_plain_when_stderr_is_not_a_terminal() {
    let (console, _stdout, stderr) = styled_console(
        false,
        false,
        false,
        styling_env(None, Some("xterm-256color"), Some("1"), None, None),
        coconsole::ColorChoice::Auto,
    );

    console.error("boom").unwrap();

    assert_eq!(stderr.text(), "boom\n");
}

#[test]
fn no_color_presence_disables_styling_on_a_terminal() {
    // Present-but-empty NO_COLOR still disables: presence carries
    // the meaning (06.06).
    let (console, _stdout, stderr) = styled_console(
        false,
        true,
        true,
        styling_env(Some(""), Some("xterm-256color"), None, None, None),
        coconsole::ColorChoice::Auto,
    );

    console.error("boom").unwrap();

    assert_eq!(stderr.text(), "boom\n");
}

#[test]
fn term_dumb_disables_styling_on_a_terminal() {
    let (console, _stdout, stderr) = styled_console(
        false,
        true,
        true,
        styling_env(None, Some("dumb"), None, None, None),
        coconsole::ColorChoice::Auto,
    );

    console.warning("careful").unwrap();

    assert_eq!(stderr.text(), "careful\n");
}

#[test]
fn clicolor_zero_disables_styling_on_a_terminal() {
    let (console, _stdout, stderr) = styled_console(
        false,
        true,
        true,
        styling_env(None, Some("xterm-256color"), Some("0"), None, None),
        coconsole::ColorChoice::Auto,
    );

    console.info("ready").unwrap();

    assert_eq!(stderr.text(), "ready\n");
}

#[test]
fn clicolor_one_does_not_force_styling_onto_a_pipe() {
    // CLICOLOR non-"0" permits color; it does not force it — the
    // stream capability below it in the chain still decides.
    let (console, _stdout, stderr) = styled_console(
        false,
        false,
        false,
        styling_env(None, Some("xterm-256color"), Some("1"), None, None),
        coconsole::ColorChoice::Auto,
    );

    console.error("boom").unwrap();

    assert_eq!(stderr.text(), "boom\n");
}

#[test]
fn clicolor_force_styles_a_pipe() {
    let (console, _stdout, stderr) = styled_console(
        false,
        false,
        false,
        styling_env(None, None, None, Some("1"), None),
        coconsole::ColorChoice::Auto,
    );

    console.error("boom").unwrap();

    assert_eq!(stderr.text(), "\x1b[31mboom\x1b[0m\n");
}

#[test]
fn force_color_styles_a_pipe_and_beats_no_color() {
    let (console, _stdout, stderr) = styled_console(
        false,
        false,
        false,
        styling_env(Some("1"), Some("dumb"), Some("0"), None, Some("2")),
        coconsole::ColorChoice::Auto,
    );

    console.warning("careful").unwrap();

    assert_eq!(stderr.text(), "\x1b[33mcareful\x1b[0m\n");
}

#[test]
fn clicolor_force_zero_falls_through_to_force_color() {
    // CLICOLOR_FORCE="0" forces nothing; FORCE_COLOR then decides
    // the force slot.
    let (console, _stdout, stderr) = styled_console(
        false,
        false,
        false,
        styling_env(None, None, None, Some("0"), Some("1")),
        coconsole::ColorChoice::Auto,
    );

    console.error("boom").unwrap();

    assert_eq!(stderr.text(), "\x1b[31mboom\x1b[0m\n");
}

#[test]
fn force_color_zero_beats_an_explicit_always() {
    let (console, _stdout, stderr) = styled_console(
        false,
        true,
        true,
        styling_env(None, Some("xterm-256color"), None, None, Some("0")),
        coconsole::ColorChoice::Always,
    );

    console.error("boom").unwrap();

    assert_eq!(stderr.text(), "boom\n");
}

#[test]
fn force_variables_beat_an_explicit_never() {
    let (console, _stdout, stderr) = styled_console(
        false,
        false,
        false,
        styling_env(None, None, None, Some("1"), None),
        coconsole::ColorChoice::Never,
    );

    console.info("ready").unwrap();

    assert_eq!(stderr.text(), "\x1b[36mready\x1b[0m\n");
}

#[test]
fn explicit_always_beats_no_color_term_dumb_clicolor_zero_and_a_pipe() {
    let (console, _stdout, stderr) = styled_console(
        false,
        false,
        false,
        styling_env(Some(""), Some("dumb"), Some("0"), None, None),
        coconsole::ColorChoice::Always,
    );

    console.error("boom").unwrap();

    assert_eq!(stderr.text(), "\x1b[31mboom\x1b[0m\n");
}

#[test]
fn explicit_never_is_plain_on_a_terminal() {
    let (console, _stdout, stderr) = styled_console(
        false,
        true,
        true,
        styling_env(None, Some("xterm-256color"), Some("1"), None, None),
        coconsole::ColorChoice::Never,
    );

    console.error("boom").unwrap();

    assert_eq!(stderr.text(), "boom\n");
}

#[test]
fn machine_mode_emits_no_ansi_even_with_force_variables_set() {
    // The top of the D34 chain: machine outranks
    // CLICOLOR_FORCE/FORCE_COLOR, a terminal stderr and every
    // other signal, for every level.
    let (console, _stdout, stderr) = styled_console(
        false,
        true,
        true,
        styling_env(
            Some(""),
            Some("xterm-256color"),
            Some("1"),
            Some("1"),
            Some("3"),
        ),
        coconsole::ColorChoice::Machine,
    );

    console.info("ready").unwrap();
    console.warning("careful").unwrap();
    console.error("boom").unwrap();

    assert_eq!(stderr.text(), "ready\ncareful\nboom\n");
    assert!(!console.stdout_styled());
    assert!(!console.stderr_styled());
}

#[test]
fn styling_is_decided_per_stream_role() {
    // stdout a terminal, stderr a pipe: only stdout is styled,
    // and messages (stderr) stay plain.
    let (console, _stdout, stderr) = styled_console(
        false,
        true,
        false,
        styling_env(None, Some("xterm-256color"), None, None, None),
        coconsole::ColorChoice::Auto,
    );

    assert!(console.stdout_styled());
    assert!(!console.stderr_styled());
    console.error("boom").unwrap();
    assert_eq!(stderr.text(), "boom\n");

    // The mirror image.
    let (console, _stdout, _stderr) = styled_console(
        false,
        false,
        true,
        styling_env(None, Some("xterm-256color"), None, None, None),
        coconsole::ColorChoice::Auto,
    );

    assert!(!console.stdout_styled());
    assert!(console.stderr_styled());
}

#[test]
fn raw_writes_are_never_styled_or_stripped() {
    // Styling wraps framed messages only; raw writes pass through
    // byte-for-byte, codes the caller put there included.
    let (console, stdout, stderr) = styled_console(
        false,
        true,
        true,
        styling_env(None, Some("xterm-256color"), None, None, None),
        coconsole::ColorChoice::Auto,
    );
    assert!(console.stderr_styled());

    console.write_stdout(b"plain out").unwrap();
    console
        .write_stderr(b"caller \x1b[35mcode\x1b[0m kept")
        .unwrap();

    assert_eq!(stdout.text(), "plain out");
    assert_eq!(stderr.text(), "caller \x1b[35mcode\x1b[0m kept");
}

#[test]
fn with_color_choice_shares_the_streams_and_keeps_the_original_choice() {
    let (console, _stdout, stderr) = styled_console(
        false,
        false,
        false,
        styling_env(None, None, None, None, None),
        coconsole::ColorChoice::Auto,
    );
    let styled = console
        .clone()
        .with_color_choice(coconsole::ColorChoice::Always);

    // The original facade is untouched by the derivation...
    assert_eq!(console.color_choice(), coconsole::ColorChoice::Auto);
    assert_eq!(styled.color_choice(), coconsole::ColorChoice::Always);
    console.info("plain").unwrap();
    styled.info("bright").unwrap();

    // ...but both write into the same injected stderr sink.
    assert_eq!(stderr.text(), "plain\n\x1b[36mbright\x1b[0m\n");
}

#[test]
fn the_default_choice_is_auto() {
    let (console, _stdout, _stderr) = injected_console();

    assert_eq!(console.color_choice(), coconsole::ColorChoice::Auto);
    // The nonterminal default snapshot styles nothing.
    assert!(!console.stderr_styled());
}
