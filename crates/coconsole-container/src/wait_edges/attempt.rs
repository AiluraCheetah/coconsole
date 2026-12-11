//! Resolution attempts and thread-local attempt ancestry: one chain is
//! one attempt, and nested resolutions reuse the ambient attempt.

use std::cell::RefCell;
use std::sync::Arc;

use super::coordinator::{Coordinator, Shared};

/// One live resolution chain. Dropping it removes any edge still attributed
/// to it (for example after an unwinding constructor).
pub(crate) struct Attempt {
    pub(super) id: u64,
    pub(super) shared: Shared,
}

impl Attempt {
    /// The shareable node identity recorded by slots this chain owns.
    pub(crate) fn identity(&self) -> AttemptIdentity {
        AttemptIdentity {
            id: self.id,
            shared: self.shared.clone(),
        }
    }
}

impl Drop for Attempt {
    fn drop(&mut self) {
        let mut state = self
            .shared
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let stale: Vec<u64> = state
            .edges
            .iter()
            .filter(|(_, (from, to, _, _))| *from == self.id || *to == self.id)
            .map(|(id, _)| *id)
            .collect();
        for id in stale {
            state.edges.remove(&id);
            state.inactive_edges.remove(&id);
        }
    }
}

/// Cheap copy of an attempt's node identity, stored by owned singleton slots.
#[derive(Clone)]
pub(crate) struct AttemptIdentity {
    pub(super) id: u64,
    pub(super) shared: Shared,
}

impl AttemptIdentity {
    /// Whether both identities name the same attempt node in the same graph.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        self.id == other.id && Arc::ptr_eq(&self.shared.state, &other.shared.state)
    }
}

thread_local! {
    /// Ambient ancestry of the resolution chain running on this thread:
    /// outermost first. Synchronous resolution uses a single entry (nested
    /// calls reuse it); asynchronous polls may push a second identity when a
    /// future created elsewhere is polled inside another chain, which is how
    /// a self-wait is told apart from a concurrent sibling branch.
    static CURRENT_ATTEMPT: RefCell<Vec<AttemptIdentity>> = const { RefCell::new(Vec::new()) };
}

/// Scope of the resolution chain running on this thread.
///
/// The outermost resolution creates the attempt; nested resolutions reuse it.
/// Dropping the outermost scope (normally or while unwinding) clears the
/// thread-local identity and releases the attempt's leftover edges.
pub(crate) struct AttemptScope {
    _attempt: Option<Attempt>,
}

impl AttemptScope {
    /// Enters the ambient attempt scope, reusing any ambient attempt.
    pub(crate) fn enter(coordinator: &Coordinator) -> Self {
        let attempt = CURRENT_ATTEMPT.with(|cell| {
            let mut cell = cell.borrow_mut();
            if !cell.is_empty() {
                None
            } else {
                let attempt = coordinator.attempt();
                cell.push(attempt.identity());
                Some(attempt)
            }
        });
        Self { _attempt: attempt }
    }
}

impl Drop for AttemptScope {
    fn drop(&mut self) {
        if self._attempt.is_some() {
            CURRENT_ATTEMPT.with(|cell| {
                let _ = cell.borrow_mut().pop();
            });
        }
    }
}

/// Poll-scoped installation of one resolution chain's identity.
///
/// Asynchronous resolution futures may be polled on any thread and may move
/// between polls, so the chain identity lives in the future and is installed
/// into the thread-local scope for the duration of each poll. Nested polls
/// keep the enclosing identity (the chain-reuse rule); dropping the guard
/// restores whatever was there before, which is nothing at the outermost
/// poll of the chain.
pub(crate) struct InstalledAttempt {
    installed: bool,
}

impl InstalledAttempt {
    /// Installs `identity` as ambient for this poll; restores on drop.
    pub(crate) fn install(identity: &AttemptIdentity) -> Self {
        let installed = CURRENT_ATTEMPT.with(|cell| {
            let mut cell = cell.borrow_mut();
            let top = cell.last();
            if top.is_some_and(|ambient| ambient.is_same(identity)) {
                false
            } else {
                cell.push(identity.clone());
                true
            }
        });
        Self { installed }
    }
}

impl Drop for InstalledAttempt {
    fn drop(&mut self) {
        if self.installed {
            CURRENT_ATTEMPT.with(|cell| {
                let _ = cell.borrow_mut().pop();
            });
        }
    }
}

/// Identity of the resolution chain running on this thread, if any: the
/// innermost ambient identity (the top of the ancestry stack).
pub(crate) fn current_attempt() -> Option<AttemptIdentity> {
    CURRENT_ATTEMPT.with(|cell| cell.borrow().last().cloned())
}

thread_local! {
    /// Singleton constructors currently being polled on this thread, as
    /// `(slot, lease token)` frames. A sibling poll runs after the first
    /// child's frame popped, so only a resolution nested inside the
    /// owner's own constructor poll sees its frame: that distinguishes a
    /// recursive self-wait (cycle) from a sibling branch (wait).
    static CONSTRUCTOR_STACK: RefCell<Vec<(usize, u64)>> = const { RefCell::new(Vec::new()) };
}

/// Frame marking one constructor poll on this thread; popped on drop,
/// including during unwinding.
pub(crate) struct ConstructorFrame;

/// Marks this thread as constructing (`slot`, `token`) until the frame drops.
pub(crate) fn enter_constructor(slot: usize, token: u64) -> ConstructorFrame {
    CONSTRUCTOR_STACK.with(|cell| cell.borrow_mut().push((slot, token)));
    ConstructorFrame
}

impl Drop for ConstructorFrame {
    fn drop(&mut self) {
        CONSTRUCTOR_STACK.with(|cell| {
            let _ = cell.borrow_mut().pop();
        });
    }
}

/// Whether `(slot, token)` is on this thread's constructor stack.
pub(crate) fn in_constructor(slot: usize, token: u64) -> bool {
    CONSTRUCTOR_STACK.with(|cell| cell.borrow().contains(&(slot, token)))
}

#[cfg(test)]
mod tests {
    use crate::wait_edges::Coordinator;

    #[test]
    fn attempt_scope_is_reused_by_nested_resolution_and_cleared_after() {
        use super::{AttemptScope, current_attempt};

        let c = Coordinator::new();
        assert!(current_attempt().is_none());
        {
            let _outer = AttemptScope::enter(&c);
            let outer = current_attempt().expect("outer attempt");
            {
                let _inner = AttemptScope::enter(&c);
                let inner = current_attempt().expect("nested resolution reuses it");
                assert_eq!(inner.id, outer.id);
            }
            assert!(
                current_attempt().is_some(),
                "dropping a nested scope keeps the enclosing attempt"
            );
        }
        assert!(
            current_attempt().is_none(),
            "dropping the outermost scope clears the thread identity"
        );
    }

    #[test]
    fn attempt_scope_clears_the_thread_identity_while_unwinding() {
        use super::{AttemptScope, current_attempt};

        let c = Coordinator::new();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _scope = AttemptScope::enter(&c);
            assert!(current_attempt().is_some());
            panic!("boom");
        }));
        assert!(result.is_err());
        assert!(current_attempt().is_none());
    }
}
