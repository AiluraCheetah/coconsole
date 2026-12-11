//! Shared test harness helpers for in-repo tests.
//!
//! Bounded-wait helpers for futures, plus the stream fixtures and
//! bounded-execution helper the Stage 06 stream cases use (test
//! streams that never touch process globals, and a timeout that
//! bounds a blocking read instead of hanging the suite). This crate
//! depends on no other workspace crate and uses only `std`, so the
//! fixtures stay usable without pulling the facade into the harness.

use std::{
    future::Future,
    io::{self, Write},
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

/// Polls `future` until it completes, bounded by a 10 second deadline.
///
/// A future that stays pending past the deadline panics with
/// "future did not complete within the block_on deadline" instead of
/// spinning the test thread forever. The 1ms sleep between polls only
/// guards a stalled future; futures exercised here are ready promptly.
pub fn complete<F: Future>(future: F) -> F::Output {
    let mut future = Box::pin(future);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(output) => return output,
            Poll::Pending => {
                assert!(
                    Instant::now() < deadline,
                    "future did not complete within the block_on deadline"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

/// Runs `work` on a spawned thread and returns its result if it
/// completes within `timeout`; returns `None` only when the deadline
/// passes while the worker is still running.
///
/// A worker that panics (or otherwise exits without producing a
/// value) disconnects the channel and makes this function panic
/// instead of returning `None`: a panicked worker must never be
/// mistaken for a genuine timeout, or a blocked-read assertion could
/// pass while the code under test actually failed.
///
/// This is the timeout that bounds blocking stream reads in tests:
/// a read on an open pipe with no data blocks indefinitely (Stage 06
/// decision D31 keeps blocking reads), so the harness — not the code
/// under test — enforces the bound and a stuck case fails instead of
/// hanging the suite. The worker thread is detached; a timed-out
/// worker stays parked and is reaped when the test process exits.
pub fn complete_within<T: Send + 'static>(
    timeout: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    match receiver.recv_timeout(timeout) {
        Ok(value) => Some(value),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            panic!("complete_within worker panicked or exited without sending a result")
        }
    }
}

/// An in-memory output sink whose contents stay observable after it
/// is moved into the code under test.
///
/// Clones share one buffer, so a test keeps one handle, hands a clone
/// to the stream under test, and asserts on what was written through
/// the retained handle — no process-global stream mutation involved.
#[derive(Clone, Default)]
pub struct SharedBuffer {
    bytes: Arc<Mutex<Vec<u8>>>,
}

impl SharedBuffer {
    /// Creates an empty shared buffer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns a snapshot of everything written so far.
    pub fn contents(&self) -> Vec<u8> {
        self.bytes
            .lock()
            .expect("shared buffer mutex poisoned by a panicked writer")
            .clone()
    }

    /// Returns the buffered bytes as UTF-8 text.
    ///
    /// Panics if the buffered bytes are not valid UTF-8; use
    /// [`contents`](SharedBuffer::contents) for binary expectations.
    pub fn text(&self) -> String {
        String::from_utf8(self.contents()).expect("shared buffer holds valid UTF-8")
    }
}

impl Write for SharedBuffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut bytes = self
            .bytes
            .lock()
            .expect("shared buffer mutex poisoned by a panicked writer");
        bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A reader that never yields bytes: every read blocks forever.
///
/// This models an open pipe with no data — the stdin state a
/// noninteractive case must survive. Pair it with
/// [`complete_within`] so the test is bounded by the harness timeout
/// instead of hanging.
pub struct BlockingReader;

impl BlockingReader {
    /// Creates a reader whose reads block forever.
    pub fn new() -> Self {
        Self
    }
}

impl Default for BlockingReader {
    fn default() -> Self {
        Self::new()
    }
}

impl io::Read for BlockingReader {
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        loop {
            std::thread::park();
        }
    }
}

/// Polls `future` exactly once, panicking with `message` if it is pending.
///
/// For immediacy assertions: sites that require a future to be ready on
/// the first poll keep that semantics instead of loosening to [`complete`].
pub fn complete_immediately<F: Future>(future: F, message: &str) -> F::Output {
    let mut future = Box::pin(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("{message}"),
    }
}
