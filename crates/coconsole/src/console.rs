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
//! capabilities and styling remain later substages (06.06-06.07)
//! composed behind the same facade.

use std::io::{self, BufRead, Write};
use std::sync::{Arc, Mutex, MutexGuard};

use coconsole_core::capability::{Availability, Capability, CapabilityBoundary};

/// Locks one stream role, recovering the guard if a previous holder
/// panicked while holding it: a poisoned role must not permanently
/// disable the facade, and each role recovers independently.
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
pub struct Streams {
    input: Mutex<Box<dyn ConsoleInput>>,
    stdout: Mutex<Box<dyn Write + Send>>,
    stderr: Mutex<Box<dyn Write + Send>>,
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
        }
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

/// Composed console facade: the handler-facing owner of the
/// framework's terminal streams and capability snapshot (SPEC-16,
/// substage 06.04 / #13).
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
    streams: Streams,
    capabilities: Vec<CapabilityBoundary>,
}

impl Console {
    /// Creates a `Console` over the process streams
    /// ([`Streams::process`]).
    ///
    /// Construction does not read: no input is consumed (and nothing
    /// can block) until [`read_line`](Console::read_line) is called.
    pub fn new() -> Self {
        Self::with_streams(Streams::process())
    }

    /// Creates a `Console` reading from an injected input source,
    /// writing to the process stdout/stderr.
    ///
    /// Tests inject in-memory sources here instead of mutating
    /// process stream state; production composition passes a std
    /// stream. The source is boxed behind [`ConsoleInput`] so the
    /// facade type stays concrete (see the type-level docs).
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
    pub fn with_streams(streams: Streams) -> Self {
        Self::with_streams_and_capabilities(streams, Vec::new())
    }

    /// Creates a `Console` over an injected set of stream roles plus
    /// the capability snapshot in effect for the invocation.
    ///
    /// The snapshot is stored as supplied; availability lookup follows
    /// the execution-context rule that the first boundary for a
    /// capability wins (see [`capability`](Console::capability)).
    pub fn with_streams_and_capabilities(
        streams: Streams,
        capabilities: Vec<CapabilityBoundary>,
    ) -> Self {
        Self {
            inner: Arc::new(ConsoleInner {
                streams,
                capabilities,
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

    /// Reads one line from stdin, appending it to `buf`.
    ///
    /// Mirrors `BufRead::read_line` exactly: the line (including its
    /// terminator, when present) is appended to `buf`, the number of
    /// bytes appended is returned, and end of input is `Ok(0)` with
    /// nothing appended. The read is synchronous and may block (D31).
    ///
    /// # Errors
    ///
    /// Propagates the injected source's `io` error unchanged.
    pub fn read_line(&self, buf: &mut String) -> io::Result<usize> {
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
    /// # Errors
    ///
    /// Propagates the injected stderr sink's `io` error unchanged,
    /// whether it fails while writing or while flushing.
    pub fn message(&self, level: MessageLevel, text: &str) -> io::Result<()> {
        let mut stderr = lock(&self.inner.streams.stderr);
        crate::text_output::write_text_message(&mut *stderr, level, text)?;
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
