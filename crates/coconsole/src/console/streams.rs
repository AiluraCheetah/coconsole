//! Stream roles behind [`Console`]: injectable stdin/stdout/stderr
//! handles, each behind its own lock.

use std::io::{self, BufRead, Write};
use std::sync::{Mutex, MutexGuard};

/// Locks one role, recovering the guard if a holder panicked.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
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
/// waiting for input; no readiness polling is performed. Whether a
/// read is allowed at all in noninteractive or machine mode is a
/// [`Console`] policy question, not one for implementations of this trait.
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
/// stdout for primary results, stderr for diagnostics.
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
/// the Windows VT save/activate/restore exception. A value
/// from [`Streams::new`] wraps caller-supplied streams the facade
/// does not own, so it never triggers a console-mode mutation.
pub struct Streams {
    pub(super) input: Mutex<Box<dyn ConsoleInput>>,
    pub(super) stdout: Mutex<Box<dyn Write + Send>>,
    pub(super) stderr: Mutex<Box<dyn Write + Send>>,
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
    /// then stderr sink, in role order.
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
    /// Only composition-owned terminals may be mutated.
    pub(crate) fn is_process_owned(&self) -> bool {
        self.process_owned
    }
}
