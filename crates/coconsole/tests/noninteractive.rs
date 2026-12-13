//! Slice D (Stage 06, 06.15 / #25): noninteractive reads and the
//! stdin read path, proven through injected streams and the shared
//! `coconsole-test-support` harness — never process globals.
//!
//! Decided precedence (D30/D31/D44, maintainer decision of
//! 2026-12-11): a caller-supplied noninteractive `Console` fails
//! closed with the classified unavailable-input outcome before any
//! read is attempted; an interactive `Console` reads may block and
//! only the harness enforces timeouts; EOF stays the std `Ok(0)`
//! success on the interactive path. The machine-mode cell (#85)
//! lands behind the #20 seam: an invocation whose resolved mode
//! is machine refuses reads with the same outcome, without any
//! caller flag, on the sync and async paths.

use std::{
    io::{self, BufReader, Cursor},
    process::ExitCode,
    sync::Arc,
    time::Duration,
};

use coconsole::{
    Application, Console, OutputMode, Services, Streams, TerminalCapabilities, TerminalEnvironment,
    command,
};
#[cfg(feature = "json")]
use coconsole_test_support::complete;
use coconsole_test_support::{BlockingReader, SharedBuffer, complete_within};

mod common;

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

/// Composition-root facades for the invocation-level cases below:
/// the input each facade starts with is queued by the test under
/// the shared serial lock, and the built facade is stashed so a
/// test can read through it after the invocation ends.
mod declarations {
    use std::io::Cursor;
    use std::sync::Mutex;

    use coconsole::{Console, Streams, singleton};
    use coconsole_test_support::SharedBuffer;

    // Function-local statics (TO-CNT-01): per-test state behind
    // accessors, serialized by the common serial lock in the
    // invocation-level cases below.
    fn pending_input() -> &'static Mutex<Option<Vec<u8>>> {
        static PENDING_INPUT: Mutex<Option<Vec<u8>>> = Mutex::new(None);
        &PENDING_INPUT
    }

    fn built_slot() -> &'static Mutex<Option<Console>> {
        static LAST_BUILT: Mutex<Option<Console>> = Mutex::new(None);
        &LAST_BUILT
    }

    pub fn queue_input(bytes: &[u8]) {
        *pending_input().lock().unwrap() = Some(bytes.to_vec());
    }

    #[cfg(feature = "json")]
    pub fn last_built() -> Option<Console> {
        built_slot().lock().unwrap().clone()
    }

    pub fn build_with(interactive: bool) -> Console {
        let input = pending_input().lock().unwrap().take().unwrap_or_default();
        let console = Console::with_streams(Streams::new(
            Cursor::new(input),
            SharedBuffer::new(),
            SharedBuffer::new(),
        ));
        let console = if interactive {
            console
        } else {
            console.with_interactive(false)
        };
        *built_slot().lock().unwrap() = Some(console.clone());
        console
    }

    #[singleton]
    pub fn console() -> Console {
        build_with(true)
    }
}

/// The noninteractive composition root: service identity follows
/// the factory name, so this also publishes as `console`.
mod noninteractive_declarations {
    use coconsole::{Console, singleton};

    #[singleton]
    pub fn console() -> Console {
        super::declarations::build_with(false)
    }
}

/// One read attempt encoded with its buffer afterwards, so a
/// handler can report the outcome through its return value.
fn describe_read(console: &Console, derive_interactive: bool) -> String {
    let console = if derive_interactive {
        console.clone().with_interactive(true)
    } else {
        console.clone()
    };
    let mut buf = String::from("keep");
    let outcome = match console.read_line(&mut buf) {
        Ok(read) => format!("ok:{read}"),
        Err(error) => format!("err:{:?}:{}", error.kind(), error),
    };
    format!("{outcome}|{buf}")
}

#[command]
fn read_probe(console: Arc<Console>) -> String {
    format!(
        "{}|{}",
        describe_read(&console, false),
        describe_read(&console, true)
    )
}

#[cfg(feature = "json")]
#[command]
async fn read_probe_async(console: Arc<Console>) -> String {
    format!(
        "{}|{}",
        describe_read(&console, false),
        describe_read(&console, true)
    )
}

/// Both probe reads refused with the classified outcome and
/// nothing appended (D44), for the injected facade and for an
/// explicitly interactive derivation of it.
#[cfg(feature = "json")]
const REFUSED_PROBE: &str = "err:Unsupported:input unavailable: noninteractive mode|keep\
    |err:Unsupported:input unavailable: noninteractive mode|keep";

#[test]
fn text_invocation_reads_through_the_injected_console() {
    let _guard = common::lock_serial();
    declarations::queue_input(b"ready\n");
    let mut services = Services::new();
    services.register(declarations::console::SERVICE).unwrap();
    let app = Application::new("tool")
        .services(services.freeze())
        .root(read_probe::COMMAND)
        .unwrap();

    let outcome = app.try_run_with_args_and_output_mode(["tool"], OutputMode::Text);

    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    // The first read consumes the line; the derived second read
    // reaches EOF on the interactive path (Ok(0)).
    assert_eq!(outcome.stdout, "ok:6|keepready\n|ok:0|keep\n");
    assert_eq!(outcome.stderr, "");
}

#[test]
fn caller_noninteractive_console_still_refuses_under_a_text_invocation() {
    let _guard = common::lock_serial();
    declarations::queue_input(b"ready\n");
    let mut services = Services::new();
    services
        .register(noninteractive_declarations::console::SERVICE)
        .unwrap();
    let app = Application::new("tool")
        .services(services.freeze())
        .root(read_probe::COMMAND)
        .unwrap();

    let outcome = app.try_run_with_args_and_output_mode(["tool"], OutputMode::Text);

    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    // Caller composition decides here: the direct read refuses,
    // and an explicitly interactive derivation reads again. (The
    // machine-mode cases below refuse both.)
    assert_eq!(
        outcome.stdout,
        "err:Unsupported:input unavailable: noninteractive mode|keep|ok:6|keepready\n"
    );
}

#[cfg(feature = "json")]
#[test]
fn machine_mode_read_refuses_with_the_classified_outcome() {
    let _guard = common::lock_serial();
    declarations::queue_input(b"ready\n");
    let mut services = Services::new();
    services.register(declarations::console::SERVICE).unwrap();
    let app = Application::new("tool")
        .services(services.freeze())
        .root(read_probe::COMMAND)
        .unwrap();

    let outcome = app.try_run_with_args_and_output_mode(["tool"], OutputMode::Machine);

    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, format!("{REFUSED_PROBE}\n"));
    assert_eq!(outcome.stderr, "");

    // The refusals touched nothing: after the invocation, the
    // same facade (interactive by composition) still reads the
    // queued line.
    let built = declarations::last_built().expect("the factory built the facade");
    let mut line = String::new();
    assert_eq!(built.read_line(&mut line).unwrap(), 6);
    assert_eq!(line, "ready\n");
}

#[cfg(feature = "json")]
#[test]
fn machine_mode_read_refuses_on_the_async_path() {
    let _guard = common::lock_serial();
    declarations::queue_input(b"ready\n");
    let mut services = Services::new();
    services.register(declarations::console::SERVICE).unwrap();
    let app = Application::new("tool")
        .services(services.freeze())
        .root(read_probe_async::COMMAND)
        .unwrap();

    let outcome = complete(common::execute_root_async(&app, None, ["tool", "--json"])).unwrap();

    assert_eq!(common::returned(outcome), REFUSED_PROBE);
}
