//! Signal-to-cancellation bridge.
//!
//! Translates supported process signals into a cancellation request on
//! the active invocation's [`CancellationToken`](crate::CancellationToken):
//! SIGINT, SIGTERM and SIGHUP on Unix, and console Ctrl+C / Ctrl+Break
//! events on Windows (via `ctrlc`'s `termination` support). The request
//! is cooperative only — dispatch and handlers observe it exactly like a
//! token cancelled any other way; nothing here promises forced
//! termination or supervision.
//!
//! The bridge is installed by the process entry points when an
//! application opts in with `Application::signals()` and the `signals`
//! feature is enabled. Installation happens once per process (the
//! handler reads the token registered at that point, so per-invocation
//! registration needs no reinstall). A signal that arrives after
//! installation but before the invocation context registers its token
//! is remembered and cancels that token on registration, so no signal
//! is lost in that window. Without the opt-in no handler is installed
//! and default signal disposition applies.

use std::sync::{
    Mutex, MutexGuard,
    atomic::{AtomicBool, Ordering},
};

use crate::CancellationToken;
#[cfg(feature = "signals")]
use crate::ProcessOutcome;
#[cfg(feature = "signals")]
use crate::text_output::PipelineRendering;

/// Bridge state under one lock: a signal handler's
/// read-decide-store sequence must be atomic with respect to
/// `begin`/`register`/`clear`. Otherwise a handler stalled between
/// reading the active token and remembering the signal could store a
/// stale pending flag after the next invocation reset it, and the
/// fresh token would be cancelled by a request that predates it.
struct BridgeState {
    /// Token of the invocation in dispatch, when one
    /// registered.
    active: Option<CancellationToken>,
    /// A supported signal arrived while no token was registered.
    pending: bool,
}

static STATE: Mutex<BridgeState> = Mutex::new(BridgeState {
    active: None,
    pending: false,
});
/// The OS handler is installed (once per process; never uninstalled).
static INSTALLED: AtomicBool = AtomicBool::new(false);
/// The invocation entering dispatch opted in. The handler outlives a
/// single invocation (it cannot be uninstalled), so registration also
/// requires this gate: a later invocation that did not opt in must not
/// be cancelled by a handler installed for an earlier one.
static ENABLED: AtomicBool = AtomicBool::new(false);

fn lock_state() -> MutexGuard<'static, BridgeState> {
    // A poisoned slot only means a previous holder panicked; the
    // registration state remains usable either way.
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Installs the process signal handler once, resetting any remembered
/// signal from a previous invocation in this process.
///
/// Fails when a handler is already installed outside this bridge (for
/// example by the consumer): the existing handler is left untouched and
/// the caller reports the failure without running the invocation.
pub(crate) fn install() -> Result<(), String> {
    begin();
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    match ctrlc::set_handler(request_cancellation) {
        Ok(()) => Ok(()),
        Err(error) => {
            INSTALLED.store(false, Ordering::SeqCst);
            Err(format!("{error}"))
        }
    }
}

/// Forgets any signal remembered before this invocation starts, so a
/// signal meant for a previous invocation cannot pre-cancel this one.
pub(crate) fn begin() {
    lock_state().pending = false;
}

/// The ctrlc handler body: cancel the active token, or remember the
/// signal for the next registration when no invocation is dispatching.
/// The read-decide-store sequence runs under the state lock; the
/// cancellation itself is requested after releasing it.
pub(crate) fn request_cancellation() {
    let active = {
        let mut state = lock_state();
        match state.active.clone() {
            Some(token) => Some(token),
            None => {
                state.pending = true;
                None
            }
        }
    };
    if let Some(token) = active {
        token.cancel();
    }
}

/// Records whether the invocation entering a process entry point
/// opted in. Registration only happens for opted-in invocations.
pub(crate) fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::SeqCst);
}

/// Registers the token of the invocation entering dispatch, cancelling
/// it immediately when a signal already arrived since installation.
/// A no-op while the bridge is not installed or the invocation did not
/// opt in, so contexts created without the opt-in never touch the slot.
pub(crate) fn register(token: &CancellationToken) {
    if !INSTALLED.load(Ordering::SeqCst) || !ENABLED.load(Ordering::SeqCst) {
        return;
    }
    let pending = {
        let mut state = lock_state();
        state.active = Some(token.clone());
        std::mem::replace(&mut state.pending, false)
    };
    if pending {
        token.cancel();
    }
}

/// Detaches the finished invocation's token, forgets any signal that
/// arrived after dispatch completed, and closes the opt-in gate.
pub(crate) fn clear() {
    {
        let mut state = lock_state();
        state.active = None;
        state.pending = false;
    }
    ENABLED.store(false, Ordering::SeqCst);
}

/// Installs the signal-to-cancellation bridge for one process entry
/// when the application opted in; otherwise does nothing. On
/// installation failure the invocation does not run.
#[cfg(feature = "signals")]
pub(crate) fn begin_signal_bridge(enabled: bool) -> Result<(), crate::CommandError> {
    // Signal-to-cancellation bridge (#212).
    set_enabled(enabled);
    if enabled {
        install().map_err(|error| {
            crate::CommandError::general(format!("failed to install signal handler: {error}"))
        })
    } else {
        Ok(())
    }
}

/// Detaches the finished invocation from the signal bridge.
#[cfg(feature = "signals")]
pub(crate) fn end_signal_bridge(enabled: bool) {
    // Signal-to-cancellation bridge (#212).
    if enabled {
        clear();
    }
}

/// Installs the bridge for one in-process invocation, rendering
/// an installation failure as captured process output instead of
/// writing to the process streams like the `run*` entry points do.
#[cfg(feature = "signals")]
pub(crate) fn begin_captured_signal_bridge(enabled: bool) -> Result<(), ProcessOutcome> {
    // Persistent in-process invocations (#214).
    begin_signal_bridge(enabled).map_err(|error| {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let exit_code = crate::text_output::render_captured_with_rendering(
            Err(error),
            &[],
            &[],
            PipelineRendering::Text,
            &mut stdout,
            &mut stderr,
        );
        ProcessOutcome {
            exit_code,
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CancellationToken;

    /// The bridge statics are process-wide; serialize the unit tests
    /// that manipulate them and reset to a known state.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn reset() {
        *lock_state() = BridgeState {
            active: None,
            pending: false,
        };
        INSTALLED.store(false, Ordering::SeqCst);
        ENABLED.store(false, Ordering::SeqCst);
    }

    fn serialized() -> MutexGuard<'static, ()> {
        let guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        reset();
        guard
    }

    #[test]
    fn signal_after_registration_cancels_the_active_token() {
        let _guard = serialized();
        INSTALLED.store(true, Ordering::SeqCst);
        set_enabled(true);

        let token = CancellationToken::new();
        register(&token);
        assert!(!token.is_cancelled());

        request_cancellation();
        assert!(token.is_cancelled());
    }

    #[test]
    fn signal_before_registration_pre_cancels_on_register() {
        let _guard = serialized();
        INSTALLED.store(true, Ordering::SeqCst);
        set_enabled(true);

        request_cancellation();

        let token = CancellationToken::new();
        register(&token);
        assert!(token.is_cancelled());
    }

    #[test]
    fn clear_detaches_the_finished_token() {
        let _guard = serialized();
        INSTALLED.store(true, Ordering::SeqCst);
        set_enabled(true);

        let finished = CancellationToken::new();
        register(&finished);
        clear();

        request_cancellation();
        assert!(!finished.is_cancelled());

        // The signal remembered after clear belongs to no invocation:
        // beginning the next process entry forgets it.
        let next = CancellationToken::new();
        begin();
        register(&next);
        assert!(!next.is_cancelled());
    }

    #[test]
    fn pending_signal_is_consumed_by_exactly_one_registration() {
        let _guard = serialized();
        INSTALLED.store(true, Ordering::SeqCst);
        set_enabled(true);

        request_cancellation(); // no active token: remembered

        let first = CancellationToken::new();
        register(&first);
        assert!(first.is_cancelled());

        let second = CancellationToken::new();
        register(&second);
        assert!(!second.is_cancelled(), "pending signal applies once");
    }

    #[test]
    fn clear_and_begin_forget_a_remembered_signal() {
        let _guard = serialized();
        INSTALLED.store(true, Ordering::SeqCst);
        set_enabled(true);

        request_cancellation();
        clear();
        set_enabled(true);
        let after_clear = CancellationToken::new();
        register(&after_clear);
        assert!(!after_clear.is_cancelled());

        request_cancellation();
        begin();
        let after_begin = CancellationToken::new();
        register(&after_begin);
        assert!(!after_begin.is_cancelled());
    }

    #[test]
    fn registration_requires_the_opt_in_gate() {
        let _guard = serialized();
        INSTALLED.store(true, Ordering::SeqCst);

        // Installed by an earlier opted-in invocation, but this one
        // did not opt in: its token is never registered.
        let token = CancellationToken::new();
        register(&token);
        request_cancellation();
        assert!(!token.is_cancelled());
    }

    #[test]
    fn register_without_install_does_not_touch_the_slot() {
        let _guard = serialized();

        let token = CancellationToken::new();
        register(&token);
        request_cancellation();
        assert!(!token.is_cancelled());
    }

    #[test]
    fn lifecycle_transitions_wait_for_the_state_lock() {
        let _guard = serialized();
        INSTALLED.store(true, Ordering::SeqCst);
        set_enabled(true);

        use std::sync::mpsc;
        use std::time::Duration;

        // Hold the state lock as a signal handler inside its critical
        // section would: begin/register must not interleave with it,
        // or a stale pending flag could cross the reset.
        let state = lock_state();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            begin();
            let token = CancellationToken::new();
            register(&token);
            sender.send(token.is_cancelled()).unwrap();
        });
        assert!(
            receiver.recv_timeout(Duration::from_millis(100)).is_err(),
            "begin/register must wait for the in-flight signal request"
        );
        drop(state);
        let cancelled = receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("begin/register complete once the lock is released");
        assert!(!cancelled, "a stale pending signal cannot cross begin");
    }
}
