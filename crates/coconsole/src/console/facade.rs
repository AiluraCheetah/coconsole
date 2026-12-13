//! The composed `Console` facade: stream/capability/terminal snapshots
//! owned behind per-role locks, plus message and stream I/O.

use std::io::{self, Write};
use std::sync::Arc;

use crate::core_contracts::capability::{Availability, Capability, CapabilityBoundary};

use super::diagnostic_capture::{machine_invocation_active, record_diagnostic};
use super::streams::lock;
use super::styling::{ColorChoice, MessageLevel, styling_decision};
use super::terminal_capabilities::TerminalCapabilities;
use super::vt_activation::VtRestore;
use super::{ConsoleInput, INPUT_UNAVAILABLE_MESSAGE, Streams};

/// VT guard for a composed facade: only styled, owned handles.
fn vt_restore_for(inner: &ConsoleInner) -> VtRestore {
    let styled =
        |terminal| styling_decision(&inner.terminal_capabilities, inner.color_choice, terminal);
    VtRestore::enable(
        inner.streams.is_process_owned(),
        styled(inner.terminal_capabilities.stdout_is_terminal()),
        styled(inner.terminal_capabilities.stderr_is_terminal()),
    )
}

/// Composed console facade: the handler-facing owner of the
/// framework's terminal streams, capability snapshot and terminal
/// snapshot.
///
/// `Console` is concrete rather than generic over its streams so
/// handler signatures name one type no matter which sources and
/// sinks were injected; they are boxed at the construction boundary
/// behind [`Streams`]. Each stream role sits behind its own lock
///: a call holds only its role's lock, only for the brief
/// synchronous operation inside the call, so no lock is ever held
/// across an `await` point — the methods are synchronous and their
/// guards drop before they return. Rendering and exit-status mapping
/// stay with the single text pipeline and the core error contract
/// behind this facade; redaction attaches at that pipeline's
/// normalization stage.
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
    // holder drops.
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
    /// caller-supplied snapshot wins over detection. The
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
    /// This is the explicit-override composition point:
    /// the choice takes its styling precedence slot here — below the
    /// force variables, above `NO_COLOR`. [`ColorChoice::Machine`]
    /// never styles, whatever the environment says; it is a styling
    /// gate only and does not select the output mode.
    /// Streams and snapshots are shared, not rebound; clones of
    /// the original keep the original choice.
    #[must_use]
    pub fn with_color_choice(self, color_choice: ColorChoice) -> Self {
        if color_choice == self.inner.color_choice {
            return self;
        }
        self.derive(|inner| {
            inner.color_choice = color_choice;
        })
    }

    /// Derives a facade sharing streams/snapshots, registering styled
    /// handles with the VT registry so they activate now.
    fn derive(self, change: impl FnOnce(&mut ConsoleInner)) -> Self {
        let mut inner = ConsoleInner {
            streams: Arc::clone(&self.inner.streams),
            capabilities: self.inner.capabilities.clone(),
            terminal_capabilities: self.inner.terminal_capabilities.clone(),
            color_choice: self.inner.color_choice,
            interactive: self.inner.interactive,
            _vt_restore: Arc::new(VtRestore::enable(
                self.inner.streams.is_process_owned(),
                false,
                false,
            )),
        };
        change(&mut inner);
        inner._vt_restore = Arc::new(vt_restore_for(&inner));
        Self {
            inner: Arc::new(inner),
        }
    }

    fn compose(
        streams: Streams,
        capabilities: Vec<CapabilityBoundary>,
        terminal_capabilities: TerminalCapabilities,
        color_choice: ColorChoice,
    ) -> Self {
        let streams = Arc::new(streams);
        // VT activates only for a styled, composition-owned terminal
        //; injected streams never mutate console mode.
        let styled =
            |terminal: bool| styling_decision(&terminal_capabilities, color_choice, terminal);
        let vt_restore = Arc::new(VtRestore::enable(
            streams.is_process_owned(),
            styled(terminal_capabilities.stdout_is_terminal()),
            styled(terminal_capabilities.stderr_is_terminal()),
        ));
        Self {
            inner: Arc::new(ConsoleInner {
                streams,
                capabilities,
                terminal_capabilities,
                color_choice,
                // Interactive by default; the caller opts out
                // explicitly at composition ().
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
    /// wins. A facade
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
    /// environment captured at composition. A facade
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

    /// Derives a facade sharing this one's streams/snapshots with the
    /// given interactivity instead. Caller interactivity wins over
    /// detection; the source facade is unchanged.
    #[must_use]
    pub fn with_interactive(self, interactive: bool) -> Self {
        if interactive == self.inner.interactive {
            return self;
        }
        self.derive(|inner| {
            inner.interactive = interactive;
        })
    }

    /// Whether [`read_line`](Console::read_line) attempts reads.
    /// Interactive by default; the terminal snapshot never decides
    /// this. This reports the composed choice only: an active
    /// machine-mode invocation additionally refuses reads
    /// regardless of it (see [`read_line`](Console::read_line)).
    pub fn interactive(&self) -> bool {
        self.inner.interactive
    }

    /// Whether the stdout role would be styled under the styling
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
    /// emitted) under the styling precedence for the stderr role.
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
    /// Mirrors `BufRead::read_line` interactively: appends the line,
    /// returns bytes appended, `Ok(0)` at EOF. Synchronous, may block
    ///; no polling; the terminal snapshot never gates it.
    /// A noninteractive facade refuses before touching the source
    ///: nothing appended, nothing consumed. EOF is not that
    /// refusal — interactive at-EOF still returns `Ok(0)`.
    ///
    /// Active machine mode refuses the same way, without any
    /// caller flag: a read attempted while a machine-mode
    /// invocation executes (the handler and hook bodies, inside
    /// the dispatch span or poll segment) fails with the
    /// classified outcome before the source is touched, whatever
    /// this facade's composed interactivity — an explicitly
    /// interactive derivation does not re-enable reads during
    /// that invocation. Reads from work spawned outside an
    /// invocation's own dispatch segments keep only the composed
    /// policy, and outside any invocation the composed choice
    /// alone decides.
    ///
    /// # Errors
    ///
    /// Classified unavailable-input error ([`io::ErrorKind::Unsupported`],
    /// fixed message `input unavailable: noninteractive mode`) when
    /// noninteractive or under active machine mode; otherwise the
    /// source's `io` error unchanged.
    pub fn read_line(&self, buf: &mut String) -> io::Result<usize> {
        if !self.inner.interactive || machine_invocation_active() {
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
    /// the single output pipeline.
    ///
    /// In text mode every level — info, warning and error — is a
    /// diagnostic and goes to stderr; stdout is reserved for primary
    /// results and stays untouched, whatever the invocation result.
    /// During a machine-mode invocation the message is
    /// instead captured into that invocation's folded diagnostics —
    /// suppressed on success, folded into the versioned error
    /// document on failure — and nothing is
    /// written to any sink. The folded text is the message without
    /// its stream terminator (exactly one trailing `\n` removed
    /// when present): termination is framing of the written form,
    /// while the document carries message content. Capture follows
    /// the invocation's own execution flow — per poll segment on
    /// asynchronous paths — so concurrent invocations never mix.
    /// Messages issued outside that flow (for example from tasks
    /// or threads the handler spawns itself, which execute outside
    /// the invocation's poll segments) are not captured and write
    /// through here exactly as in text mode.
    /// The message is terminated with exactly one `\n`: added when
    /// missing, never doubled when present; an empty message is a
    /// single blank line. This termination policy covers messages
    /// only; native-return termination is a separate policy.
    ///
    /// When the stderr role is styled under the styling precedence
    /// ([`stderr_styled`](Console::stderr_styled)), the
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
        // Machine-mode capture: inside a machine-mode
        // invocation this message is recorded into that
        // invocation's folded diagnostics instead of reaching any
        // sink, so a failing invocation's stderr stays the one
        // parseable document and a successful one's stays clean.
        if record_diagnostic(level, text) {
            return Ok(());
        }
        let styled = self.stderr_styled();
        let mut stderr = lock(&self.inner.streams.stderr);
        crate::output::write_text_message(&mut *stderr, level, text, styled)?;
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
