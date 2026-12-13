//! Per-invocation diagnostic capture for machine mode, with
//! per-invocation isolation semantics. The composition and message
//! surface stay in the parent module.

use std::{
    cell::RefCell,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
};

use std::io::Write;

use super::{MessageLevel, lock};
use crate::{machine_error::MachineDiagnostic, output::OutputMode};

/// Per-invocation capture state for handler diagnostics in machine mode.
///
/// The execution boundary creates one capture per invocation whose
/// resolved mode is machine and enters it around dispatch (see
/// [`DiagnosticCaptureFuture`] for the asynchronous paths).
/// [`Console::message`] records into the innermost entered capture
/// on the executing thread instead of writing to its sink, so
/// concurrent invocations never mix and the composed `Console`
/// singleton — identity, frozen services, and per-stream locks —
/// is unchanged. The pipeline folds the taken diagnostics into
/// the versioned error document on failure and drops them on
/// success. A disabled capture (text
/// mode) never records: entering it is a no-op and messages keep
/// their text-mode write-through behavior exactly.
#[derive(Clone)]
pub(crate) struct DiagnosticCapture {
    enabled: bool,
    /// `None` exactly when disabled: text-mode dispatches never
    /// allocate a buffer they cannot record into.
    buffer: Option<Arc<Mutex<Vec<MachineDiagnostic>>>>,
}

impl DiagnosticCapture {
    /// A capture active exactly when `mode` is machine.
    pub(crate) fn for_mode(mode: OutputMode) -> Self {
        Self {
            enabled: mode.is_machine(),
            buffer: mode.is_machine().then(|| Arc::new(Mutex::new(Vec::new()))),
        }
    }

    /// Takes the diagnostics recorded into this capture, in
    /// recording order. Later takes see only later recordings.
    pub(crate) fn take(&self) -> Vec<MachineDiagnostic> {
        match &self.buffer {
            Some(buffer) => lock(buffer).drain(..).collect(),
            None => Vec::new(),
        }
    }

    /// Enters this capture on the current thread until the guard
    /// drops. A disabled capture enters nothing.
    pub(crate) fn enter(&self) -> DiagnosticCaptureGuard {
        if self.enabled {
            CAPTURE_STACK.with(|stack| stack.borrow_mut().push(self.clone()));
        }
        DiagnosticCaptureGuard {
            capture: self.enabled.then(|| self.clone()),
        }
    }
}

/// Guard removing one entered [`DiagnosticCapture`] from the
/// current thread's capture stack on drop (including unwinding).
pub(crate) struct DiagnosticCaptureGuard {
    capture: Option<DiagnosticCapture>,
}

impl Drop for DiagnosticCaptureGuard {
    fn drop(&mut self) {
        if let Some(capture) = &self.capture {
            CAPTURE_STACK.with(|stack| {
                let mut stack = stack.borrow_mut();
                if let Some(position) = stack.iter().rposition(|entered| {
                    entered
                        .buffer
                        .as_ref()
                        .zip(capture.buffer.as_ref())
                        .is_some_and(|(a, b)| Arc::ptr_eq(a, b))
                }) {
                    stack.remove(position);
                }
            });
        }
    }
}

thread_local! {
 /// Captures of the machine-mode invocations executing on this
 /// thread, innermost last. Execution enters one capture per
 /// poll segment (asynchronous paths) or per synchronous
 /// dispatch, so interleaved invocations on one thread each
 /// record into their own buffer and nested invocations record
 /// into the innermost.
    static CAPTURE_STACK: RefCell<Vec<DiagnosticCapture>> = const { RefCell::new(Vec::new()) };
}

/// Whether a machine-mode invocation is active on this thread.
///
/// A capture is entered for the whole synchronous dispatch span
/// or around each poll segment of the asynchronous dispatch, so a
/// non-empty stack is exactly "this thread is executing inside a
/// machine-mode invocation", with the same boundaries as
/// diagnostic capture itself: work a handler spawns itself runs
/// outside those segments and is not covered.
/// [`Console::read_line`](super::Console::read_line) consults
/// this so active machine mode makes reads noninteractive
/// without mutating the composed singleton — the same
/// per-invocation isolation messages already rely on.
pub(crate) fn machine_invocation_active() -> bool {
    CAPTURE_STACK.with(|stack| !stack.borrow().is_empty())
}

/// Records one framed diagnostic into the innermost capture entered
/// on this thread, when any. Returns
/// whether the message was captured (and therefore must not also
/// be written to a sink). The recorded text is the message
/// without its stream terminator — exactly one trailing `\n`
/// removed when present — because termination is stream framing
/// and the folded document carries message content, matching
/// what text mode writes minus the terminator. The buffer lock
/// is held only for the push, never across an await point (no
/// stream lock is involved at all).
pub(crate) fn record_diagnostic(level: MessageLevel, text: &str) -> bool {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let capture = CAPTURE_STACK.with(|stack| stack.borrow().last().cloned());
    if let Some(capture) = capture
        && let Some(buffer) = &capture.buffer
    {
        lock(buffer).push(MachineDiagnostic::new(level, text));
        return true;
    }
    false
}

/// Future wrapper entering `capture` around every poll of the
/// inner future (per-invocation isolation): an asynchronous
/// invocation may migrate threads and interleave with others
/// between polls, so capture follows poll segments on whichever
/// thread is polling, never ambient state held across an await.
/// The guard drops at the end of each poll (and on unwind), so
/// other work polled on the same thread between segments is
/// never captured into this invocation.
pub(crate) struct DiagnosticCaptureFuture<F> {
    capture: DiagnosticCapture,
    inner: Pin<Box<F>>,
}

impl<F> DiagnosticCaptureFuture<F> {
    pub(crate) fn new(capture: DiagnosticCapture, future: F) -> Self {
        Self {
            capture,
            inner: Box::pin(future),
        }
    }
}

impl<F: Future> Future for DiagnosticCaptureFuture<F> {
    type Output = F::Output;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        // Both fields are `Unpin`, so the projection is safe.
        let this = self.get_mut();
        let _guard = this.capture.enter();
        this.inner.as_mut().poll(cx)
    }
}

/// Surfaces diagnostics captured during a machine-mode invocation
/// whose caller uses a non-rendering executor wrapper:
/// those wrappers discard the `_full` tuple's diagnostics element
/// and render no document, so the captured handler messages are
/// written as plain terminated diagnostics lines instead of
/// vanishing (pre-capture they wrote through to the sink).
/// Text-mode invocations capture nothing, so this is a no-op
/// there. Write failures are ignored, like other best-effort
/// diagnostic surfacing at this boundary.
pub(crate) fn surface_dropped_diagnostics(
    stderr: &mut impl Write,
    diagnostics: &[MachineDiagnostic],
) {
    for diagnostic in diagnostics {
        let _ = crate::output::write_text_message(
            stderr,
            diagnostic.level(),
            diagnostic.message(),
            false,
        );
    }
}
