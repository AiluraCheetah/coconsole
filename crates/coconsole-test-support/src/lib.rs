//! Shared test harness helpers for in-repo tests.
//!
//! Bounded-wait helpers for futures and blocking work, stream
//! fixtures, a deterministic rendezvous gate, shared error fixtures,
//! and a simple call recorder. This crate
//! depends on no other workspace crate and uses only `std`, so the
//! fixtures stay usable without pulling the facade into the harness.

use std::{
    error::Error,
    future::Future,
    io::{self, Write},
    pin::Pin,
    sync::{Arc, Condvar, Mutex},
    task::{Context, Poll, Wake, Waker},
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
/// a read on an open pipe with no data blocks indefinitely, so the
/// harness — not the code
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

/// One scripted step of a [`ScriptedWriter`] call.
#[derive(Clone, Debug)]
pub enum ScriptStep {
    /// Accept at most this many bytes of the offered buffer.
    Accept(usize),
    /// Accept at most this many bytes, then yield the thread: a
    /// slow sink. Handing out partial writes with a yield between
    /// them is what lets a missing per-call stream lock interleave
    /// whole calls in a concurrency test; repeat the step per
    /// expected `write` call (past the end of the script every
    /// write accepts all).
    AcceptYield(usize),
    /// Accept the whole offered buffer.
    All,
    /// Park until this gate is released, then accept the whole
    /// offered buffer. The park is bounded (10 seconds): a test
    /// driver that dies before releasing fails the joined thread
    /// instead of parking it forever.
    Gate(Arc<Gate>),
    /// Fail with an `io::Error` of this kind; the error message
    /// names the kind (`broken pipe`, `permission denied`,
    /// `interrupted`, or `scripted sink failure`).
    Err(io::ErrorKind),
}

/// Interior scripted-sink state, shared by every clone of a
/// [`ScriptedWriter`] so a writer moved behind a stream role lock
/// stays observable through a retained handle.
struct ScriptedState {
    write_steps: Vec<ScriptStep>,
    flush_steps: Vec<ScriptStep>,
    received: Vec<u8>,
    write_calls: usize,
    flush_calls: usize,
}

/// A sink whose `write` and `flush` calls consume per-call step
/// scripts (past the end of a script: accept everything, flush
/// succeeds), recording the bytes accepted and counting every
/// attempt, so failure-class and no-retry behavior is assertable
/// per call. This is the one scripted failing-sink double for
/// in-repo tests; suites must not define local copies.
///
/// Clones share one state: hand a clone to the code under test
/// (for example into `Streams::new`, where the writer sits behind
/// the facade's role lock) and assert through the retained handle.
#[derive(Clone)]
pub struct ScriptedWriter {
    state: Arc<Mutex<ScriptedState>>,
}

impl ScriptedWriter {
    /// A sink failing per the given per-call scripts.
    pub fn new(write_steps: Vec<ScriptStep>, flush_steps: Vec<ScriptStep>) -> Self {
        Self {
            state: Arc::new(Mutex::new(ScriptedState {
                write_steps,
                flush_steps,
                received: Vec::new(),
                write_calls: 0,
                flush_calls: 0,
            })),
        }
    }

    /// A sink that accepts and flushes everything.
    pub fn ok() -> Self {
        Self::new(Vec::new(), Vec::new())
    }

    /// Returns a snapshot of the bytes accepted so far, in order.
    pub fn received(&self) -> Vec<u8> {
        self.lock_state().received.clone()
    }

    /// Returns how many `write` calls were attempted.
    pub fn write_calls(&self) -> usize {
        self.lock_state().write_calls
    }

    /// Returns how many `flush` calls were attempted.
    pub fn flush_calls(&self) -> usize {
        self.lock_state().flush_calls
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, ScriptedState> {
        self.state
            .lock()
            .expect("scripted writer mutex poisoned by a panicked writer")
    }

    /// The step for this `write` call; the counter advances under
    /// the lock, the step itself is acted on after releasing it.
    fn next_write_step(&self) -> ScriptStep {
        let mut state = self.lock_state();
        state.write_calls += 1;
        state
            .write_steps
            .get(state.write_calls - 1)
            .cloned()
            .unwrap_or(ScriptStep::All)
    }

    /// Records the first `accepted` bytes of `buf` as received.
    fn record_accepted(&self, buf: &[u8], accepted: usize) {
        self.lock_state()
            .received
            .extend_from_slice(&buf[..accepted]);
    }
}

fn scripted_error(kind: io::ErrorKind) -> io::Error {
    let message = match kind {
        io::ErrorKind::BrokenPipe => "broken pipe",
        io::ErrorKind::PermissionDenied => "permission denied",
        io::ErrorKind::Interrupted => "interrupted",
        _ => "scripted sink failure",
    };
    io::Error::new(kind, message)
}

impl Write for ScriptedWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self.next_write_step() {
            ScriptStep::All => {
                self.record_accepted(buf, buf.len());
                Ok(buf.len())
            }
            ScriptStep::Accept(limit) => {
                let accepted = limit.min(buf.len());
                self.record_accepted(buf, accepted);
                Ok(accepted)
            }
            ScriptStep::AcceptYield(limit) => {
                let accepted = limit.min(buf.len());
                self.record_accepted(buf, accepted);
                std::thread::yield_now();
                Ok(accepted)
            }
            // Park without holding the state lock, so observers can
            // still read received bytes and counters mid-write.
            ScriptStep::Gate(gate) => {
                gate.owner_block_bounded(Duration::from_secs(10));
                self.record_accepted(buf, buf.len());
                Ok(buf.len())
            }
            ScriptStep::Err(kind) => Err(scripted_error(kind)),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut state = self.lock_state();
        state.flush_calls += 1;
        match state.flush_steps.get(state.flush_calls - 1) {
            Some(ScriptStep::Err(kind)) => Err(scripted_error(*kind)),
            _ => Ok(()),
        }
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

/// Polls `future` exactly once with a no-op waker.
pub fn poll<F: Future>(future: &mut Pin<Box<F>>) -> Poll<F::Output> {
    future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
}

/// Upper bound for one concurrent scenario run by [`run_bounded`].
pub const SCENARIO_BOUND: Duration = Duration::from_secs(10);

/// Runs `scenario` on a spawned thread, panicking if it does not finish
/// within [`SCENARIO_BOUND`] (a stuck owner/waiter must fail fast, not
/// hang the suite). On success the thread is joined.
pub fn run_bounded<R: Send + 'static>(scenario: impl FnOnce() -> R + Send + 'static) -> R {
    let (sender, receiver) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        let _ = sender.send(scenario());
    });
    match receiver.recv_timeout(SCENARIO_BOUND) {
        Ok(value) => {
            handle.join().expect("scenario thread finished");
            value
        }
        Err(_) => panic!(
            "concurrent scenario did not finish within {SCENARIO_BOUND:?}: \
             an owner or waiter is stuck (possible deadlock)"
        ),
    }
}

/// Deterministic owner/waiter rendezvous: one attempt blocks until the
/// test releases it, so competing callers queue while it runs. No sleeps:
/// every wait is a condvar wait on explicit state.
#[derive(Debug)]
pub struct Gate {
    state: Mutex<GateState>,
    changed: Condvar,
}

#[derive(Clone, Copy, Debug)]
struct GateState {
    owner_blocked: bool,
    waiters_ready: usize,
    released: bool,
}

impl Default for Gate {
    fn default() -> Self {
        Self::new()
    }
}

impl Gate {
    /// Creates a closed gate.
    pub const fn new() -> Self {
        Self {
            state: Mutex::new(GateState {
                owner_blocked: false,
                waiters_ready: 0,
                released: false,
            }),
            changed: Condvar::new(),
        }
    }

    /// Resets the gate to its initial closed state.
    pub fn reset(&self) {
        *self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = GateState {
            owner_blocked: false,
            waiters_ready: 0,
            released: false,
        };
    }

    /// Marks the owner blocked, then waits until [`release`](Self::release).
    pub fn owner_block(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.owner_blocked = true;
        self.changed.notify_all();
        while !state.released {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    /// Marks the owner blocked, then waits until [`release`](Self::release)
    /// or `timeout` passes. Returns `true` when released, `false`
    /// on timeout: the bounded form of [`owner_block`](Self::owner_block)
    /// for writers a test driver must never park forever.
    pub fn owner_block_bounded(&self, timeout: Duration) -> bool {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.owner_blocked = true;
        self.changed.notify_all();
        let deadline = Instant::now() + timeout;
        while !state.released {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            state = self
                .changed
                .wait_timeout(state, remaining)
                .unwrap_or_else(|poison| poison.into_inner())
                .0;
        }
        true
    }

    /// Waits until an owner has blocked on this gate or `timeout`
    /// passes. Returns `true` when an owner blocked, `false` on
    /// timeout: the bounded form of
    /// [`wait_owner_blocked`](Self::wait_owner_blocked), so a writer
    /// that never parks fails the test instead of parking the suite.
    pub fn wait_owner_blocked_bounded(&self, timeout: Duration) -> bool {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let deadline = Instant::now() + timeout;
        while !state.owner_blocked {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            state = self
                .changed
                .wait_timeout(state, remaining)
                .unwrap_or_else(|poison| poison.into_inner())
                .0;
        }
        true
    }

    /// Waits until an owner has blocked on this gate.
    pub fn wait_owner_blocked(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        while !state.owner_blocked {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    /// Records that one waiter is ready.
    pub fn waiter_ready(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.waiters_ready += 1;
        self.changed.notify_all();
    }

    /// Waits until at least `count` waiters have reported ready.
    pub fn wait_waiters_ready(&self, count: usize) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        while state.waiters_ready < count {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    /// Releases the blocked owner and every current waiter.
    pub fn release(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.released = true;
        self.changed.notify_all();
    }
}

/// Root error fixture: the bottom of a two-level source chain.
#[derive(Debug)]
pub struct RootError;

impl core::fmt::Display for RootError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("root cause")
    }
}

impl Error for RootError {}

/// Outer error fixture wrapping [`RootError`] as its source.
#[derive(Debug)]
pub struct OuterError(pub RootError);

impl core::fmt::Display for OuterError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("outer failure")
    }
}

impl Error for OuterError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.0)
    }
}

/// Simple message error fixture carrying a static message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageError(pub &'static str);

impl core::fmt::Display for MessageError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.0)
    }
}

impl Error for MessageError {}

static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Appends one entry to the shared call log.
pub fn record_call(value: impl Into<String>) {
    CALLS
        .lock()
        .expect("call recorder mutex poisoned")
        .push(value.into());
}

/// Drains the shared call log.
pub fn take_calls() -> Vec<String> {
    core::mem::take(&mut *CALLS.lock().expect("call recorder mutex poisoned"))
}

/// A gate whose future never blocks the polling thread: waiters park on a
/// stored waker until [`open`](Self::open) wakes them.
pub struct AsyncGate {
    open: Mutex<bool>,
    waker: Mutex<Option<Waker>>,
}

impl Default for AsyncGate {
    fn default() -> Self {
        Self::new()
    }
}

impl AsyncGate {
    /// Creates a closed gate.
    pub const fn new() -> Self {
        Self {
            open: Mutex::new(false),
            waker: Mutex::new(None),
        }
    }

    /// Future resolving once the gate is opened.
    pub fn wait(&self) -> impl Future<Output = ()> + '_ {
        std::future::poll_fn(|cx| {
            if *self.open.lock().expect("async gate mutex poisoned") {
                Poll::Ready(())
            } else {
                *self.waker.lock().expect("async gate waker mutex poisoned") =
                    Some(cx.waker().clone());
                Poll::Pending
            }
        })
    }

    /// Opens the gate and wakes the current waiter, if any.
    pub fn open(&self) {
        *self.open.lock().expect("async gate mutex poisoned") = true;
        if let Some(waker) = self
            .waker
            .lock()
            .expect("async gate waker mutex poisoned")
            .take()
        {
            waker.wake();
        }
    }

    /// Closes the gate again; the stored waker is dropped.
    pub fn reset(&self) {
        *self.open.lock().expect("async gate mutex poisoned") = false;
        *self.waker.lock().expect("async gate waker mutex poisoned") = None;
    }
}

/// Waker that counts how many times it was woken.
#[derive(Debug, Default)]
pub struct CountingWaker(Mutex<usize>);

impl Wake for CountingWaker {
    fn wake(self: Arc<Self>) {
        *self.0.lock().expect("counting waker mutex poisoned") += 1;
    }

    fn wake_by_ref(self: &Arc<Self>) {
        *self.0.lock().expect("counting waker mutex poisoned") += 1;
    }
}

impl CountingWaker {
    /// Number of wakeups observed so far.
    pub fn count(&self) -> usize {
        *self.0.lock().expect("counting waker mutex poisoned")
    }
}

/// Creates a counting waker and its counter handle.
pub fn counting_waker() -> (Arc<CountingWaker>, Waker) {
    let counter = Arc::new(CountingWaker::default());
    let waker = Waker::from(counter.clone());
    (counter, waker)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "future did not complete within the block_on deadline")]
    fn complete_times_out_after_the_deadline() {
        complete(std::future::pending::<()>());
    }

    #[test]
    #[should_panic(expected = "probe future must complete immediately")]
    fn complete_immediately_panics_on_a_pending_future() {
        complete_immediately(
            std::future::pending::<()>(),
            "probe future must complete immediately",
        );
    }

    #[test]
    #[should_panic(expected = "panicked or exited without sending")]
    fn complete_within_panicked_worker_is_not_a_timeout() {
        // A worker that panics must fail loudly, not surface as the
        // same `None` a genuine deadline produces.
        let _ = complete_within(Duration::from_secs(5), || panic!("worker boom"));
    }

    #[test]
    fn complete_within_times_out_on_blocked_work() {
        let result = complete_within(Duration::from_millis(50), || {
            loop {
                std::thread::park();
            }
        });
        assert!(result.is_none());
    }

    #[test]
    fn scripted_writer_clones_share_received_bytes_and_counters() {
        // A clone handed to the code under test stays observable
        // through the retained handle after the move (issue #84:
        // streams moved into `Console` are behind its role lock).
        let mut writer = ScriptedWriter::new(vec![ScriptStep::Accept(2)], vec![]);
        let observed = writer.clone();

        assert_eq!(writer.write(b"abcd").unwrap(), 2);
        assert_eq!(observed.received(), b"ab");
        assert_eq!(observed.write_calls(), 1);
        assert_eq!(observed.flush_calls(), 0);
    }

    #[test]
    fn accept_yield_hands_out_partial_writes() {
        let mut writer = ScriptedWriter::new(
            vec![ScriptStep::AcceptYield(3), ScriptStep::AcceptYield(3)],
            vec![],
        );

        assert_eq!(writer.write(b"abcdef").unwrap(), 3);
        assert_eq!(writer.write(b"abcdef").unwrap(), 3);
        assert_eq!(writer.received(), b"abcabc");
        assert_eq!(writer.write_calls(), 2);
    }

    #[test]
    fn gated_step_parks_until_released_then_accepts_all() {
        let gate = Arc::new(Gate::new());
        let writer = ScriptedWriter::new(vec![ScriptStep::Gate(Arc::clone(&gate))], vec![]);
        let observed = writer.clone();

        let handle = std::thread::spawn(move || {
            let mut writer = writer;
            writer.write(b"held").unwrap()
        });

        assert!(
            gate.wait_owner_blocked_bounded(Duration::from_secs(5)),
            "gated writer never entered its write"
        );
        // Nothing is accepted while parked, and the writer state is
        // not locked across the park (this read would deadlock).
        assert!(observed.received().is_empty());

        gate.release();
        assert_eq!(handle.join().unwrap(), 4);
        assert_eq!(observed.received(), b"held");
        assert_eq!(observed.write_calls(), 1);
    }

    #[test]
    fn bounded_gate_waits_report_timeout_instead_of_parking() {
        assert!(!Gate::new().wait_owner_blocked_bounded(Duration::from_millis(10)));
        assert!(!Gate::new().owner_block_bounded(Duration::from_millis(10)));
    }
}
