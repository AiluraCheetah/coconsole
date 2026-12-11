//! The building lease: one attempt owns construction until it publishes,
//! fails, or unwinds; a stale lease never clears a newer attempt's state.

use std::task::Waker;

use crate::wait_edges::current_attempt;

use super::{SingletonSlot, SingletonState};

/// Outcome of the atomic waiter-to-owner handoff.
pub(crate) enum SingletonLeaseHandoff<'a> {
    /// The caller is now the constructing owner; its waiter registration
    /// ended in the same lock hold that granted the lease.
    Acquired(SingletonLease<'a>),
    /// Cancellation was recorded before the handoff: no lease was granted,
    /// so the caller returns its cancellation error without constructing.
    Cancelled,
    /// Another attempt owns (or has published into) the slot; the caller
    /// keeps its waiter registration and retries the resolution loop.
    Busy,
}

impl SingletonSlot {
    /// Marks the slot building under a fresh owner token. The caller must
    /// hold the state lock and have already observed the slot idle.
    pub(crate) fn grant_building_lease(state: &mut SingletonState) -> u64 {
        state.next_owner_token += 1;
        let token = state.next_owner_token;
        state.building = true;
        state.owner = Some(std::thread::current().id());
        state.owner_attempt = current_attempt();
        state.owner_token = token;
        token
    }

    /// Takes the building lease for a new attempt on this slot, atomically
    /// with observing the slot idle: returns `None` when the slot already
    /// has an owner or a published value, so two racing callers can never
    /// both become owners.
    pub(crate) fn try_begin_lease(&self) -> Option<SingletonLease<'_>> {
        let mut guard = self.lock_state();
        if guard.building || guard.value.is_some() {
            return None;
        }
        let token = Self::grant_building_lease(&mut guard);
        Some(SingletonLease {
            slot: self,
            token,
            armed: true,
        })
    }

    /// Atomically hands the building lease to a registered waiter.
    ///
    /// One lock hold observes any cancellation marker, ends the waiter
    /// registration and grants the lease, so `cancel_waiter` cannot
    /// interleave: cancellation recorded before the hold returns
    /// [`SingletonLeaseHandoff::Cancelled`] without constructing, and
    /// cancellation after the hold finds no token and is a no-op. A busy or
    /// published slot returns [`SingletonLeaseHandoff::Busy`] and keeps the
    /// waiter registered.
    pub(crate) fn try_begin_lease_for_waiter(
        &self,
        waiter_token: u64,
    ) -> SingletonLeaseHandoff<'_> {
        // Linearization point: no lock release until the handoff is decided.
        let mut guard = self.lock_state();
        if guard.building || guard.value.is_some() {
            return SingletonLeaseHandoff::Busy;
        }
        if guard.cancelled_waiter_tokens.contains(&waiter_token) {
            guard.waiters.remove(&waiter_token);
            guard.cancelled_waiter_tokens.remove(&waiter_token);
            return SingletonLeaseHandoff::Cancelled;
        }
        guard.waiters.remove(&waiter_token);
        let token = Self::grant_building_lease(&mut guard);
        SingletonLeaseHandoff::Acquired(SingletonLease {
            slot: self,
            token,
            armed: true,
        })
    }
}

/// Ownership-aware building lease for one singleton attempt.
///
/// Dropping an armed lease — on failure, cooperative cancellation, panic
/// unwinding, or any other exit from the owning attempt — releases the slot
/// and wakes its waiters, but only while the slot still carries this lease's
/// token: a stale lease dropped after a newer attempt took over, or after a
/// value was published, changes nothing.
pub(crate) struct SingletonLease<'a> {
    /// Slot this lease owns.
    pub(crate) slot: &'a SingletonSlot,
    /// Owner token granted at lease acquisition.
    pub(crate) token: u64,
    /// Whether dropping must still release the slot.
    pub(crate) armed: bool,
}

impl SingletonLease<'_> {
    /// Marks the lease spent so dropping it does not release the slot.
    pub(crate) fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for SingletonLease<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let wakers: Vec<Waker> = {
            let mut guard = self.slot.lock_state();
            if guard.building && guard.owner_token == self.token {
                self.slot.invalidate_edges(guard.owner_token);
                guard.building = false;
                guard.owner = None;
                guard.owner_attempt = None;
                guard.owner_token = 0;
                let wakers: Vec<Waker> = guard
                    .waiters
                    .iter_mut()
                    .filter_map(|(_, waker)| waker.take())
                    .collect();
                self.slot.condvar.notify_all();
                wakers
            } else {
                Vec::new()
            }
        };
        for waker in wakers {
            waker.wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(slot: &SingletonSlot) -> std::sync::MutexGuard<'_, SingletonState> {
        slot.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    #[test]
    fn stale_lease_drop_does_not_steal_the_active_lease() {
        let slot = SingletonSlot::new();
        let lease_a = slot.try_begin_lease().expect("idle slot grants a lease");
        let token_a = lease_a.token;
        drop(lease_a);
        assert!(!state(&slot).building, "dropped lease releases its slot");

        let lease_b = slot
            .try_begin_lease()
            .expect("released slot grants a lease");
        assert_ne!(lease_b.token, token_a);
        // A stale guard for the finished attempt must not clear the new
        // owner's lease when it is dropped late.
        drop(SingletonLease {
            slot: &slot,
            token: token_a,
            armed: true,
        });
        let guard = state(&slot);
        assert!(guard.building, "active lease survives a stale lease drop");
        assert_eq!(guard.owner_token, lease_b.token);
        drop(guard);

        drop(lease_b);
        let guard = state(&slot);
        assert!(!guard.building);
        assert_eq!(guard.owner_token, 0);
    }

    #[test]
    fn stale_lease_drop_does_not_clear_a_published_value() {
        let slot = SingletonSlot::new();
        let mut lease = slot.try_begin_lease().expect("idle slot grants a lease");
        let token = lease.token;
        {
            let mut guard = state(&slot);
            guard.value = Some(Box::new(7_u32) as Box<dyn core::any::Any + Send + Sync>);
            guard.building = false;
            guard.owner_token = 0;
        }
        lease.disarm();
        drop(SingletonLease {
            slot: &slot,
            token,
            armed: true,
        });
        let guard = state(&slot);
        assert!(
            guard.value.is_some(),
            "published value survives a stale drop"
        );
        assert!(!guard.building);
    }

    #[test]
    fn only_one_racing_attempt_can_take_the_lease() {
        let slot = SingletonSlot::new();
        let lease = slot.try_begin_lease().expect("idle slot grants a lease");
        assert!(
            slot.try_begin_lease().is_none(),
            "a second racing attempt must not become owner"
        );
        assert_eq!(
            state(&slot).owner_token,
            lease.token,
            "the active lease is unchanged"
        );
        drop(lease);
        assert!(
            slot.try_begin_lease().is_some(),
            "the released slot grants the lease again"
        );
    }

    #[test]
    fn stale_lease_after_handoff_does_not_clear_the_new_owner() {
        // S7 across the handoff: a lease from the previous attempt dropped
        // after the handoff granted a fresh token must not clear the new
        // owner's state.
        let slot = SingletonSlot::new();
        let stale = slot.try_begin_lease().expect("idle grants");
        let stale_token = stale.token;
        drop(stale);
        {
            let mut guard = state(&slot);
            guard.waiters.insert(7, None);
        }
        let SingletonLeaseHandoff::Acquired(lease) = slot.try_begin_lease_for_waiter(7) else {
            panic!("idle uncancelled waiter takes lease");
        };
        drop(SingletonLease {
            slot: &slot,
            token: stale_token,
            armed: true,
        });
        let guard = state(&slot);
        assert!(guard.building, "stale lease must not clear handoff owner");
        assert_eq!(guard.owner_token, lease.token);
        drop(guard);
        drop(lease);
        assert!(!state(&slot).building);
    }

    #[test]
    fn cancellation_after_handoff_is_a_noop_for_the_new_owner() {
        // The other side of the linearization point: once the handoff grants
        // the lease, the registration is already gone in the same lock hold,
        // so a late cancellation finds nothing to record and cannot steal
        // or poison the new owner's lease (owner-token protection intact).
        let slot = SingletonSlot::new();
        {
            let mut guard = state(&slot);
            guard.waiters.insert(7, None);
        }
        let SingletonLeaseHandoff::Acquired(lease) = slot.try_begin_lease_for_waiter(7) else {
            panic!("idle, uncancelled waiter must take the lease");
        };
        {
            let guard = state(&slot);
            assert!(guard.building);
            assert_eq!(guard.owner_token, lease.token);
            assert!(
                guard.waiters.is_empty(),
                "registration ends in the same lock hold that grants the lease"
            );
            assert!(guard.cancelled_waiter_tokens.is_empty());
        }
        slot.cancel_waiter(7);
        let guard = state(&slot);
        assert!(
            guard.building,
            "late cancellation cannot steal the new owner's lease"
        );
        assert_eq!(guard.owner_token, lease.token);
        assert!(
            guard.cancelled_waiter_tokens.is_empty(),
            "a late cancel records nothing"
        );
        drop(guard);

        drop(lease);
        assert!(!state(&slot).building, "the owner lease releases normally");
    }

    #[test]
    fn busy_handoff_keeps_the_waiter_registered() {
        // A handoff that finds the slot busy decides nothing: the waiter
        // stays registered so its loop can park again and observe the
        // attempt's outcome instead of losing its place.
        let slot = SingletonSlot::new();
        let lease = slot.try_begin_lease().expect("idle slot grants a lease");
        {
            let mut guard = state(&slot);
            guard.waiters.insert(7, None);
        }
        assert!(matches!(
            slot.try_begin_lease_for_waiter(7),
            SingletonLeaseHandoff::Busy
        ));
        let guard = state(&slot);
        assert!(
            guard.waiters.contains_key(&7),
            "a busy handoff must not deregister the waiter"
        );
        assert_eq!(guard.owner_token, lease.token);
        drop(guard);
        drop(lease);
    }
}
