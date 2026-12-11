//! The composed `Console` facade, starting with its input side.
//!
//! Stage 06 substage 06.01: an input interface over std streams whose
//! named consumer is the minimal stdin read on [`Console`]. Output,
//! capabilities, and stream management are later substages composed
//! behind the same facade type; this module owns input only.

use std::io::{self, BufRead};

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

/// Composed console facade: the handler-facing owner of the
/// framework's terminal streams, starting with stdin input.
///
/// `Console` is concrete rather than generic over its input source so
/// handler signatures name one type no matter which source was
/// injected; the source is boxed at the construction boundary behind
/// the [`ConsoleInput`] trait. The full composed facade (streams,
/// capabilities, rendering) is substage 06.04; this slice provides
/// only the stdin read path.
///
/// # Examples
///
/// ```rust
/// use std::io::Cursor;
///
/// use coconsole::Console;
///
/// let mut console = Console::with_input(Cursor::new(b"hello\n".to_vec()));
/// let mut line = String::new();
/// assert_eq!(console.read_line(&mut line).unwrap(), 6);
/// assert_eq!(line, "hello\n");
/// ```
pub struct Console {
    input: Box<dyn ConsoleInput>,
}

impl Console {
    /// Creates a `Console` reading from buffered process stdin.
    ///
    /// Construction does not read: no input is consumed (and nothing
    /// can block) until [`read_line`](Console::read_line) is called.
    pub fn new() -> Self {
        Self::with_input(StdinInput(io::stdin()))
    }

    /// Creates a `Console` reading from an injected input source.
    ///
    /// Tests inject in-memory sources here instead of mutating
    /// process stream state; production composition passes a std
    /// stream. The source is boxed behind [`ConsoleInput`] so the
    /// facade type stays concrete (see the type-level docs).
    pub fn with_input(input: impl ConsoleInput + 'static) -> Self {
        Self {
            input: Box::new(input),
        }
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
    pub fn read_line(&mut self, buf: &mut String) -> io::Result<usize> {
        self.input.read_line(buf)
    }
}

impl Default for Console {
    /// Equivalent to [`Console::new`]: buffered process stdin.
    fn default() -> Self {
        Self::new()
    }
}
