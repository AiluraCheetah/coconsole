//! The composed `Console` facade and the stream roles behind it.
//!
//! Stage 06 substage 06.01 put the stdin read behind [`Console`];
//! substage 06.03 (this module's stream management) adds the stdout
//! and stderr roles behind the same facade type: a [`Streams`] value
//! holding one injectable source/sink per role, composed into
//! `Console` at the construction boundary. Substage 06.04 completes
//! the composed facade (#13): each stream role sits behind its own
//! lock, the capability snapshot is owned beside the streams, and the
//! facade is `Clone` + `Sync` so handlers can receive it by value and
//! share it across tasks. Substage 06.05 adds text messages behind
//! the same facade: info, warning and error messages routed and
//! terminated by the pipeline helper in `text_output`, under the
//! stderr role's lock like every other facade call. Terminal
//! detection (06.06) is captured into a snapshot at composition and
//! carried beside the streams; styling (06.07, #16) decides per
//! stream from that snapshot under the D34 precedence, and on
//! Windows activates VT only for composition-owned process
//! terminals, with save/restore (D35). Substage 06.15 (#25) adds the
//! noninteractive read floor: a `Console` composed noninteractive
//! (caller-supplied, D30) fails `Console::read_line` closed with the
//! classified unavailable-input outcome before any read is attempted
//! (D44); interactive reads may block and only a test harness bounds
//! them (D31).

use std::io::{self, BufRead, IsTerminal, Write};
use std::sync::{Arc, Mutex, MutexGuard};

use coconsole_core::capability::{Availability, Capability, CapabilityBoundary};

/// Locks one stream role, recovering the guard if a previous holder
/// panicked while holding it: a poisoned role must not permanently
/// disable the facade, and each role recovers independently.
/// Fixed message of the classified unavailable-input outcome a
/// noninteractive [`Console`] returns from `read_line` instead of
/// attempting a read (06.15, D44; maintainer decision 2026-12-11).
const INPUT_UNAVAILABLE_MESSAGE: &str = "input unavailable: noninteractive mode";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Input interface over std streams: the source behind [`Console`]'s
/// stdin reads.
///
/// Any `std::io::BufRead + Send` source — a `Cursor` in tests, a
/// buffered file — implements this trait through the blanket
/// implementation below, so injection needs no adapter type.
/// A source that is not a `BufRead` implements the trait directly.
///
/// Implementations must match `BufRead::read_line` semantics: append
/// bytes to `buf`, return the number of bytes appended, and return
/// `Ok(0)` at end of input. Reads are synchronous and may block
/// waiting for input (Stage 06 decision D31); no readiness polling is
/// performed. Whether a read is allowed at all in noninteractive or
/// machine mode is a [`Console`] policy question owned by substage
/// 06.15, not by implementations of this trait.
pub trait ConsoleInput: Send {
    /// Appends the next line (including its terminator, if any) to
    /// `buf` and returns the number of bytes appended; `0` at EOF.
    ///
    /// # Errors
    ///
    /// Propagates the underlying source's `io` error unchanged,
    /// including invalid UTF-8 from a `BufRead` source.
    fn read_line(&mut self, buf: &mut String) -> io::Result<usize>;
}

impl<R: BufRead + Send + ?Sized> ConsoleInput for R {
    fn read_line(&mut self, buf: &mut String) -> io::Result<usize> {
        BufRead::read_line(self, buf)
    }
}

/// Process-stdin input: delegates to `Stdin::read_line`, whose reads
/// go through std's shared stdin buffer, so bytes read ahead survive
/// dropping one `Console` and creating another. A private
/// `BufReader` per `Console` would discard those bytes on drop.
struct StdinInput(io::Stdin);

impl ConsoleInput for StdinInput {
    fn read_line(&mut self, buf: &mut String) -> io::Result<usize> {
        self.0.read_line(buf)
    }
}

/// The three stream roles behind [`Console`]: stdin for input,
/// stdout for primary results, stderr for diagnostics (SPEC-16).
///
/// A `Streams` value is composed once, at the `Console` construction
/// boundary, and every source/sink is boxed behind its own role lock: the
/// input behind [`ConsoleInput`], each output behind
/// `std::io::Write + Send`. Tests inject in-memory streams here
/// instead of mutating process-global stream state; production
/// composition uses [`Streams::process`].
///
/// Construction performs no I/O: binding the process roles neither
/// reads nor writes anything, and no read can block until a
/// [`Console`] actually reads.
///
/// A value from [`Streams::process`] is composition-owned: the
/// facade owns the real terminals behind it, which is what licenses
/// the Windows VT save/activate/restore exception (D35). A value
/// from [`Streams::new`] wraps caller-supplied streams the facade
/// does not own, so it never triggers a console-mode mutation.
pub struct Streams {
    input: Mutex<Box<dyn ConsoleInput>>,
    stdout: Mutex<Box<dyn Write + Send>>,
    stderr: Mutex<Box<dyn Write + Send>>,
    process_owned: bool,
}

impl Streams {
    /// Binds the process streams: buffered process stdin (through
    /// std's shared stdin buffer, so read-ahead bytes survive
    /// dropping one `Console` and creating another) and the process
    /// stdout/stderr handles.
    pub fn process() -> Self {
        Self {
            input: Mutex::new(Box::new(StdinInput(io::stdin()))),
            stdout: Mutex::new(Box::new(io::stdout())),
            stderr: Mutex::new(Box::new(io::stderr())),
            process_owned: true,
        }
    }

    /// Injects one source/sink per role: stdin input, stdout sink,
    /// then stderr sink, in SPEC-16 role order.
    pub fn new(
        input: impl ConsoleInput + 'static,
        stdout: impl Write + Send + 'static,
        stderr: impl Write + Send + 'static,
    ) -> Self {
        Self {
            input: Mutex::new(Box::new(input)),
            stdout: Mutex::new(Box::new(stdout)),
            stderr: Mutex::new(Box::new(stderr)),
            process_owned: false,
        }
    }

    /// Whether these roles are the composition-owned process
    /// streams ([`Streams::process`]) rather than injected ones.
    /// Only composition-owned terminals may be mutated (D35).
    pub(crate) fn is_process_owned(&self) -> bool {
        self.process_owned
    }
}

/// Severity level of a text message emitted through [`Console`].
///
/// Every level is a diagnostic, never a primary result: in text mode
/// all three route to stderr (the routing table recorded in SPEC-16,
/// 06.05). Machine-mode disposition is recorded there too and belongs
/// to 06.13, with the error document it folds into.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum MessageLevel {
    /// Informational diagnostic.
    Info,
    /// Warning diagnostic: noteworthy, but not a failure.
    Warning,
    /// Error diagnostic.
    Error,
}

/// The styling policy a [`Console`] carries, supplied at
/// composition (SPEC-16, substage 06.07 / #16; decision D34).
///
/// This is the facade-local explicit override: where it sits in the
/// precedence chain is decided here, but the invocation-level mode
/// API it will eventually be wired into belongs to P1, so
/// [`ColorChoice::Machine`] is a composition-time staging flag —
/// it guarantees this facade never styles, exactly as machine mode
/// requires, without pretending to be the mode API itself.
///
/// Precedence, highest first (D34): machine >
/// `CLICOLOR_FORCE`/`FORCE_COLOR` > explicit override (`Always` /
/// `Never`) > `NO_COLOR` > `CLICOLOR`/`TERM` > stream capability.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum ColorChoice {
    /// No explicit override: the captured environment and the
    /// stream's terminal flag decide.
    #[default]
    Auto,
    /// Explicit override on: style whenever nothing above it in the
    /// precedence chain says otherwise.
    Always,
    /// Explicit override off: never style, unless a force variable
    /// above it in the chain says otherwise.
    Never,
    /// Machine mode, facade-local staging (see the type docs):
    /// never style, whatever the environment says.
    Machine,
}

/// Decides, for one output stream, whether the facade styles text
/// written to it: the D34 precedence over the captured snapshot and
/// the facade's [`ColorChoice`]. Pure over its inputs — the
/// environment was read once into the snapshot at composition
/// (06.06), so nothing here touches process globals.
///
/// Within the force slot, `CLICOLOR_FORCE` is consulted first: a
/// value other than `"0"` forces styling on. `CLICOLOR_FORCE="0"`
/// forces nothing and falls through; then a present `FORCE_COLOR`
/// decides the slot outright (`"0"` forces off — above even an
/// explicit `Always` — any other value, including empty, forces
/// on). Below the force slot, a present `NO_COLOR` (any value,
/// including empty) forces off, `CLICOLOR="0"` and `TERM="dumb"`
/// force off, and everything else falls through to the stream's
/// terminal flag.
fn styling_decision(
    capabilities: &TerminalCapabilities,
    choice: ColorChoice,
    stream_is_terminal: bool,
) -> bool {
    // Machine mode outranks every other signal, force variables
    // included: styling must never run in machine mode (D34).
    if choice == ColorChoice::Machine {
        return false;
    }
    let environment = capabilities.environment();
    if environment
        .clicolor_force()
        .is_some_and(|value| value != "0")
    {
        return true;
    }
    if let Some(force_color) = environment.force_color() {
        return force_color != "0";
    }
    match choice {
        ColorChoice::Always => return true,
        ColorChoice::Never => return false,
        ColorChoice::Auto | ColorChoice::Machine => {}
    }
    if environment.no_color().is_some() {
        return false;
    }
    if environment.clicolor() == Some("0") || environment.term() == Some("dumb") {
        return false;
    }
    stream_is_terminal
}

/// The environment values styling needs, captured once at
/// composition: `NO_COLOR`, `TERM`, `CLICOLOR`, `CLICOLOR_FORCE` and
/// `FORCE_COLOR` (SPEC-16, substage 06.06 / #15).
///
/// Each value is the variable's raw value; precedence over them is
/// decided by styling (06.07, `styling_decision`), not here.
/// `None` means the variable
/// was absent — or, on the process path, was not valid Unicode —
/// while `Some("")` is a present-but-empty variable and stays
/// distinct from absent, because presence itself carries meaning
/// (for example for `NO_COLOR`).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TerminalEnvironment {
    no_color: Option<String>,
    term: Option<String>,
    clicolor: Option<String>,
    clicolor_force: Option<String>,
    force_color: Option<String>,
}

impl TerminalEnvironment {
    /// Creates an environment snapshot from the five styling
    /// variables, in the order `no_color`, `term`, `clicolor`,
    /// `clicolor_force`, `force_color`.
    pub fn new(
        no_color: Option<String>,
        term: Option<String>,
        clicolor: Option<String>,
        clicolor_force: Option<String>,
        force_color: Option<String>,
    ) -> Self {
        Self {
            no_color,
            term,
            clicolor,
            clicolor_force,
            force_color,
        }
    }

    /// The `NO_COLOR` value, when the variable is present.
    pub fn no_color(&self) -> Option<&str> {
        self.no_color.as_deref()
    }

    /// The `TERM` value, when the variable is present.
    pub fn term(&self) -> Option<&str> {
        self.term.as_deref()
    }

    /// The `CLICOLOR` value, when the variable is present.
    pub fn clicolor(&self) -> Option<&str> {
        self.clicolor.as_deref()
    }

    /// The `CLICOLOR_FORCE` value, when the variable is present.
    pub fn clicolor_force(&self) -> Option<&str> {
        self.clicolor_force.as_deref()
    }

    /// The `FORCE_COLOR` value, when the variable is present.
    pub fn force_color(&self) -> Option<&str> {
        self.force_color.as_deref()
    }
}

/// Terminal and pipe detection for the three stream roles, plus the
/// environment values styling needs: a snapshot computed once at
/// composition and carried by [`Console`] (SPEC-16, substage
/// 06.06 / #15).
///
/// This is distinct from the feature-availability snapshot
/// ([`CapabilityBoundary`]): it records what the attached streams
/// are — a terminal or a pipe/file — never what the framework can
/// do. Detection informs defaults only: a snapshot supplied by the
/// caller at composition wins over detection (D30), which is why
/// [`TerminalCapabilities::new`] takes every value explicitly and
/// tests inject true/false here without touching process globals.
///
/// Only [`TerminalCapabilities::process`] reads process globals
/// (`IsTerminal` on the std handles, the styling `std::env`
/// variables), and it reads them once, at composition. Nothing
/// behind `Console` re-reads them per write.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TerminalCapabilities {
    stdin_is_terminal: bool,
    stdout_is_terminal: bool,
    stderr_is_terminal: bool,
    environment: TerminalEnvironment,
}

impl TerminalCapabilities {
    /// Creates a snapshot from explicitly supplied detection values:
    /// whether stdin, stdout and stderr are each a terminal (in
    /// SPEC-16 role order), plus the captured styling environment.
    ///
    /// This is the injection point: production composition that has
    /// already detected its streams, and tests, supply true/false
    /// here instead of reading process globals.
    pub fn new(
        stdin_is_terminal: bool,
        stdout_is_terminal: bool,
        stderr_is_terminal: bool,
        environment: TerminalEnvironment,
    ) -> Self {
        Self {
            stdin_is_terminal,
            stdout_is_terminal,
            stderr_is_terminal,
            environment,
        }
    }

    /// Detects the snapshot from the process streams and
    /// environment: `IsTerminal` on std stdin/stdout/stderr and the
    /// five styling variables of [`TerminalEnvironment`].
    ///
    /// This is the only constructor that reads process globals, and
    /// it reads them exactly once; the resulting snapshot is then
    /// carried by value. A variable whose value is not valid
    /// Unicode counts as absent.
    pub fn process() -> Self {
        Self {
            stdin_is_terminal: io::stdin().is_terminal(),
            stdout_is_terminal: io::stdout().is_terminal(),
            stderr_is_terminal: io::stderr().is_terminal(),
            environment: TerminalEnvironment {
                no_color: std::env::var("NO_COLOR").ok(),
                term: std::env::var("TERM").ok(),
                clicolor: std::env::var("CLICOLOR").ok(),
                clicolor_force: std::env::var("CLICOLOR_FORCE").ok(),
                force_color: std::env::var("FORCE_COLOR").ok(),
            },
        }
    }

    /// Whether stdin is a terminal (rather than a pipe or file).
    pub const fn stdin_is_terminal(&self) -> bool {
        self.stdin_is_terminal
    }

    /// Whether stdout is a terminal (rather than a pipe or file).
    pub const fn stdout_is_terminal(&self) -> bool {
        self.stdout_is_terminal
    }

    /// Whether stderr is a terminal (rather than a pipe or file).
    pub const fn stderr_is_terminal(&self) -> bool {
        self.stderr_is_terminal
    }

    /// The styling environment captured beside the terminal flags.
    pub const fn environment(&self) -> &TerminalEnvironment {
        &self.environment
    }
}

mod vt_activation;

use vt_activation::VtRestore;

/// Composed console facade: the handler-facing owner of the
/// framework's terminal streams, capability snapshot and terminal
/// snapshot (SPEC-16, substage 06.04 / #13; terminal snapshot
/// 06.06 / #15; styling 06.07 / #16).
///
/// `Console` is concrete rather than generic over its streams so
/// handler signatures name one type no matter which sources and
/// sinks were injected; they are boxed at the construction boundary
/// behind [`Streams`]. Each stream role sits behind its own lock
/// (D33): a call holds only its role's lock, only for the brief
/// synchronous operation inside the call, so no lock is ever held
/// across an `await` point — the methods are synchronous and their
/// guards drop before they return. Rendering and exit-status mapping
/// stay with the single text pipeline and the core error contract
/// behind this facade; redaction attaches at that pipeline's
/// normalization stage (06.16).
///
/// # Examples
///
/// ```rust
/// use std::io::Cursor;
///
/// use coconsole::Console;
///
/// let console = Console::with_input(Cursor::new(b"hello\n".to_vec()));
/// let mut line = String::new();
/// assert_eq!(console.read_line(&mut line).unwrap(), 6);
/// assert_eq!(line, "hello\n");
/// ```
///
/// Cloning shares the same locked streams and capability snapshot,
/// so a handler may receive the facade by value and share it across
/// tasks (`Console` is `Send + Sync`).
#[derive(Clone)]
pub struct Console {
    inner: Arc<ConsoleInner>,
}

struct ConsoleInner {
    streams: Arc<Streams>,
    capabilities: Vec<CapabilityBoundary>,
    terminal_capabilities: TerminalCapabilities,
    color_choice: ColorChoice,
    interactive: bool,
    // Held only for its Drop: releases this facade's Windows VT
    // registrations; a handle's saved mode restores when its last
    // holder drops (D35).
    _vt_restore: Arc<VtRestore>,
}

impl Console {
    /// Creates a `Console` over the process streams
    /// ([`Streams::process`]), with the terminal snapshot detected
    /// once from them ([`TerminalCapabilities::process`]).
    ///
    /// Construction does not read: no input is consumed (and nothing
    /// can block) until [`read_line`](Console::read_line) is called;
    /// detection inspects stream kinds and the environment, never
    /// stream contents.
    pub fn new() -> Self {
        Self::with_streams_and_terminal_capabilities(
            Streams::process(),
            TerminalCapabilities::process(),
        )
    }

    /// Creates a `Console` reading from an injected input source,
    /// writing to the process stdout/stderr.
    ///
    /// Tests inject in-memory sources here instead of mutating
    /// process stream state; production composition passes a std
    /// stream. The source is boxed behind [`ConsoleInput`] so the
    /// facade type stays concrete (see the type-level docs). The
    /// terminal snapshot is the nonterminal default; composition
    /// that needs detection supplies it explicitly via
    /// [`with_streams_and_terminal_capabilities`](Console::with_streams_and_terminal_capabilities).
    pub fn with_input(input: impl ConsoleInput + 'static) -> Self {
        Self::with_streams(Streams::new(input, io::stdout(), io::stderr()))
    }

    /// Creates a `Console` over an injected set of stream roles.
    ///
    /// This is the per-test injection point for all three roles at
    /// once: an in-memory stdin source and stdout/stderr sinks the
    /// test keeps handles to, with no process-global mutation.
    ///
    /// The capability snapshot is empty, so
    /// [`capability`](Console::capability) returns `None` for every
    /// capability. Composition that must expose availability to
    /// handlers should use
    /// [`with_streams_and_capabilities`](Console::with_streams_and_capabilities)
    /// with the snapshot in effect for the invocation.
    ///
    /// The terminal snapshot is equally the nonterminal default
    /// ([`TerminalCapabilities::default`]): detection cannot be
    /// recovered from boxed injected streams, so composition that
    /// must expose it should use
    /// [`with_streams_and_terminal_capabilities`](Console::with_streams_and_terminal_capabilities)
    /// with the snapshot in effect for the invocation.
    pub fn with_streams(streams: Streams) -> Self {
        Self::with_streams_and_capabilities(streams, Vec::new())
    }

    /// Creates a `Console` over an injected set of stream roles plus
    /// the capability snapshot in effect for the invocation.
    ///
    /// The snapshot is stored as supplied; availability lookup follows
    /// the execution-context rule that the first boundary for a
    /// capability wins (see [`capability`](Console::capability)).
    /// The terminal snapshot is the nonterminal default here; see
    /// [`with_streams_and_terminal_capabilities`](Console::with_streams_and_terminal_capabilities)
    /// to supply it.
    pub fn with_streams_and_capabilities(
        streams: Streams,
        capabilities: Vec<CapabilityBoundary>,
    ) -> Self {
        Self::compose(
            streams,
            capabilities,
            TerminalCapabilities::default(),
            ColorChoice::Auto,
        )
    }

    /// Creates a `Console` over an injected set of stream roles plus
    /// the terminal snapshot in effect for the invocation.
    ///
    /// The snapshot is stored as supplied and shared by clones; a
    /// caller-supplied snapshot wins over detection (D30). The
    /// capability snapshot is empty here, so
    /// [`capability`](Console::capability) returns `None` for every
    /// capability.
    pub fn with_streams_and_terminal_capabilities(
        streams: Streams,
        terminal_capabilities: TerminalCapabilities,
    ) -> Self {
        Self::compose(
            streams,
            Vec::new(),
            terminal_capabilities,
            ColorChoice::Auto,
        )
    }

    /// Derives a facade sharing this one's streams and snapshots,
    /// with the given styling policy ([`ColorChoice`]) instead.
    ///
    /// This is the explicit-override composition point (06.07):
    /// the choice takes its D34 precedence slot here — below the
    /// force variables, above `NO_COLOR` — and
    /// [`ColorChoice::Machine`] stages machine mode until the P1
    /// mode API wires invocation-level modes into the facade.
    /// Streams and snapshots are shared, not rebound; clones of
    /// the original keep the original choice.
    #[must_use]
    pub fn with_color_choice(self, color_choice: ColorChoice) -> Self {
        if color_choice == self.inner.color_choice {
            return self;
        }
        let terminal_capabilities = self.inner.terminal_capabilities.clone();
        // Register the derived choice's handles with the shared
        // VT registry (D35): handles the base facade already
        // activated gain a holder, newly styled handles are
        // activated now — never skipped just because the base
        // guard is active on some other handle.
        let vt_restore = Arc::new(VtRestore::enable(
            self.inner.streams.is_process_owned(),
            styling_decision(
                &terminal_capabilities,
                color_choice,
                terminal_capabilities.stdout_is_terminal(),
            ),
            styling_decision(
                &terminal_capabilities,
                color_choice,
                terminal_capabilities.stderr_is_terminal(),
            ),
        ));
        Self {
            inner: Arc::new(ConsoleInner {
                streams: Arc::clone(&self.inner.streams),
                capabilities: self.inner.capabilities.clone(),
                terminal_capabilities,
                color_choice,
                interactive: self.inner.interactive,
                _vt_restore: vt_restore,
            }),
        }
    }

    fn compose(
        streams: Streams,
        capabilities: Vec<CapabilityBoundary>,
        terminal_capabilities: TerminalCapabilities,
        color_choice: ColorChoice,
    ) -> Self {
        let streams = Arc::new(streams);
        // VT activates only for a styled, composition-owned
        // terminal; injected streams never reach the console-mode
        // mutation (D35). Non-Windows: always a no-op guard.
        let vt_restore = Arc::new(VtRestore::enable(
            streams.is_process_owned(),
            styling_decision(
                &terminal_capabilities,
                color_choice,
                terminal_capabilities.stdout_is_terminal(),
            ),
            styling_decision(
                &terminal_capabilities,
                color_choice,
                terminal_capabilities.stderr_is_terminal(),
            ),
        ));
        Self {
            inner: Arc::new(ConsoleInner {
                streams,
                capabilities,
                terminal_capabilities,
                color_choice,
                // Interactive by default (D31); the caller opts out
                // explicitly at composition (D30, 06.15).
                interactive: true,
                _vt_restore: vt_restore,
            }),
        }
    }

    /// The capability boundaries in effect behind this facade, in
    /// the order they were supplied at composition.
    pub fn capabilities(&self) -> &[CapabilityBoundary] {
        &self.inner.capabilities
    }

    /// Availability of one capability in the facade's snapshot.
    ///
    /// When the snapshot repeats a capability, the first boundary
    /// wins, matching `ExecutionContext::capability`. A facade
    /// composed with `with_streams` has an empty snapshot, so every
    /// capability resolves to `None` there.
    pub fn capability(&self, capability: Capability) -> Option<Availability> {
        self.inner
            .capabilities
            .iter()
            .find(|boundary| boundary.capability() == capability)
            .map(CapabilityBoundary::availability)
    }

    /// The terminal snapshot carried behind this facade: the
    /// stdin/stdout/stderr terminal flags and the styling
    /// environment captured at composition (06.06). A facade
    /// composed with `with_streams`, `with_input` or
    /// `with_streams_and_capabilities` carries the nonterminal
    /// default; see
    /// [`with_streams_and_terminal_capabilities`](Console::with_streams_and_terminal_capabilities).
    pub fn terminal_capabilities(&self) -> &TerminalCapabilities {
        &self.inner.terminal_capabilities
    }

    /// The styling policy this facade was composed with
    /// ([`ColorChoice::Auto`] unless derived via
    /// [`with_color_choice`](Console::with_color_choice)).
    pub fn color_choice(&self) -> ColorChoice {
        self.inner.color_choice
    }

    /// Derives a facade sharing this one's streams and snapshots,
    /// with the given interactivity policy instead (06.15, #25).
    ///
    /// Caller-supplied interactivity wins over detection (D30): a
    /// facade composed with `interactive == false` is
    /// noninteractive wherever detection would put it, and the
    /// derivation leaves the source facade unchanged. Active
    /// machine mode will also make reads noninteractive (D44) once
    /// the #20 mode API wires invocation-level modes in; this
    /// derivation is the composition seam that cell consumes, not a
    /// second mode mechanism. Streams and snapshots are shared,
    /// not rebound, like [`with_color_choice`](Console::with_color_choice).
    #[must_use]
    pub fn with_interactive(self, interactive: bool) -> Self {
        if interactive == self.inner.interactive {
            return self;
        }
        let terminal_capabilities = self.inner.terminal_capabilities.clone();
        // Keep this derivation's VT registrations: share the base
        // facade's guard the way styling derivations register
        // theirs, so dropping either handle counts correctly (D35).
        let vt_restore = Arc::new(VtRestore::enable(
            self.inner.streams.is_process_owned(),
            styling_decision(
                &terminal_capabilities,
                self.inner.color_choice,
                terminal_capabilities.stdout_is_terminal(),
            ),
            styling_decision(
                &terminal_capabilities,
                self.inner.color_choice,
                terminal_capabilities.stderr_is_terminal(),
            ),
        ));
        Self {
            inner: Arc::new(ConsoleInner {
                streams: Arc::clone(&self.inner.streams),
                capabilities: self.inner.capabilities.clone(),
                terminal_capabilities,
                color_choice: self.inner.color_choice,
                interactive,
                _vt_restore: vt_restore,
            }),
        }
    }

    /// Whether this facade is interactive: whether
    /// [`read_line`](Console::read_line) attempts reads at all.
    /// Every facade is interactive unless composed noninteractive
    /// via [`with_interactive`](Console::with_interactive) — the
    /// terminal snapshot never decides this (D30).
    pub fn interactive(&self) -> bool {
        self.inner.interactive
    }

    /// Whether the stdout role would be styled under the D34
    /// precedence: for callers deciding whether to emit their own
    /// ANSI on [`write_stdout`](Console::write_stdout). The facade
    /// itself styles no stdout writes — raw writes stay verbatim
    /// and framed messages go to stderr (see
    /// [`stderr_styled`](Console::stderr_styled)).
    pub fn stdout_styled(&self) -> bool {
        styling_decision(
            &self.inner.terminal_capabilities,
            self.inner.color_choice,
            self.inner.terminal_capabilities.stdout_is_terminal(),
        )
    }

    /// Whether text the facade writes to stderr is styled (ANSI
    /// emitted) under the D34 precedence for the stderr role.
    /// [`message`](Console::message) consults exactly this.
    pub fn stderr_styled(&self) -> bool {
        styling_decision(
            &self.inner.terminal_capabilities,
            self.inner.color_choice,
            self.inner.terminal_capabilities.stderr_is_terminal(),
        )
    }

    /// Reads one line from stdin, appending it to `buf`.
    ///
    /// Mirrors `BufRead::read_line` on an interactive facade: the
    /// line (including its terminator, when present) is appended to
    /// `buf`, the number of bytes appended is returned, and end of
    /// input is `Ok(0)` with nothing appended. The read is
    /// synchronous and may block waiting for input (D31); no
    /// readiness polling is performed, and the terminal snapshot
    /// never gates the read (D30).
    ///
    /// On a noninteractive facade (see
    /// [`with_interactive`](Console::with_interactive)) the read is
    /// refused before the source is touched — the classified
    /// unavailable-input outcome (D44): nothing is appended and no
    /// input is consumed. EOF is not this outcome: on the
    /// interactive path an at-EOF source still returns `Ok(0)` as
    /// before.
    ///
    /// # Errors
    ///
    /// The classified unavailable-input error ([`io::ErrorKind::Unsupported`]
    /// with the fixed message `input unavailable: noninteractive mode`)
    /// when this facade is noninteractive; otherwise propagates the
    /// injected source's `io` error unchanged.
    pub fn read_line(&self, buf: &mut String) -> io::Result<usize> {
        if !self.inner.interactive {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                INPUT_UNAVAILABLE_MESSAGE,
            ));
        }
        lock(&self.inner.streams.input).read_line(buf)
    }

    /// Writes all of `buf` to stdout (the primary-results role) and
    /// flushes the sink, so a returned write is a delivered write.
    ///
    /// # Errors
    ///
    /// Propagates the injected sink's `io` error unchanged, whether
    /// it fails while writing or while flushing.
    pub fn write_stdout(&self, buf: &[u8]) -> io::Result<()> {
        let mut stdout = lock(&self.inner.streams.stdout);
        stdout.write_all(buf)?;
        stdout.flush()
    }

    /// Writes all of `buf` to stderr (the diagnostics role) and
    /// flushes the sink, so a returned write is a delivered write.
    ///
    /// The bytes are written exactly as given: no termination or
    /// routing policy is applied. Framed diagnostics go through
    /// [`message`](Console::message) instead.
    ///
    /// # Errors
    ///
    /// Propagates the injected sink's `io` error unchanged, whether
    /// it fails while writing or while flushing.
    pub fn write_stderr(&self, buf: &[u8]) -> io::Result<()> {
        let mut stderr = lock(&self.inner.streams.stderr);
        stderr.write_all(buf)?;
        stderr.flush()
    }

    /// Emits one text message at `level`, routed and terminated by
    /// the single output pipeline (06.05, SPEC-16 routing table).
    ///
    /// In text mode every level — info, warning and error — is a
    /// diagnostic and goes to stderr; stdout is reserved for primary
    /// results and stays untouched, whatever the invocation result.
    /// The message is terminated with exactly one `\n`: added when
    /// missing, never doubled when present; an empty message is a
    /// single blank line. This termination policy covers messages
    /// only; native-return termination is a separate policy.
    ///
    /// When the stderr role is styled under the D34 precedence
    /// (06.07, [`stderr_styled`](Console::stderr_styled)), the
    /// message text is wrapped in the level's ANSI color (info
    /// cyan, warning yellow, error red) and reset before the
    /// terminator; otherwise the text passes through plain, exactly
    /// as before styling. Raw [`write_stderr`](Console::write_stderr)
    /// is never styled or stripped: it stays verbatim.
    ///
    /// # Errors
    ///
    /// Propagates the injected stderr sink's `io` error unchanged,
    /// whether it fails while writing or while flushing.
    pub fn message(&self, level: MessageLevel, text: &str) -> io::Result<()> {
        let styled = self.stderr_styled();
        let mut stderr = lock(&self.inner.streams.stderr);
        crate::text_output::write_text_message(&mut *stderr, level, text, styled)?;
        stderr.flush()
    }

    /// Emits an informational text message; see
    /// [`message`](Console::message) for routing and termination.
    ///
    /// # Errors
    ///
    /// Propagates the injected stderr sink's `io` error unchanged.
    pub fn info(&self, text: &str) -> io::Result<()> {
        self.message(MessageLevel::Info, text)
    }

    /// Emits a warning text message; see
    /// [`message`](Console::message) for routing and termination.
    ///
    /// # Errors
    ///
    /// Propagates the injected stderr sink's `io` error unchanged.
    pub fn warning(&self, text: &str) -> io::Result<()> {
        self.message(MessageLevel::Warning, text)
    }

    /// Emits an error text message; see
    /// [`message`](Console::message) for routing and termination.
    ///
    /// # Errors
    ///
    /// Propagates the injected stderr sink's `io` error unchanged.
    pub fn error(&self, text: &str) -> io::Result<()> {
        self.message(MessageLevel::Error, text)
    }
}

impl Default for Console {
    /// Equivalent to [`Console::new`]: the process streams.
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
