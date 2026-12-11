//! Asynchronous cached singleton resolution: the lease/waiter machine
//! polled across tasks, sharing the slot with the synchronous path.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::Poll;

use crate::graph;
use crate::registry::ResolveError;
use crate::wait_edges::{
    Coordinator, InstalledAttempt, LeaseKey, WaitEdge, WaitError, current_attempt,
    enter_constructor, in_constructor,
};

use super::{SingletonLease, SingletonSlot, SingletonWaiter};

/// Asynchronous counterpart of [`resolve_singleton_cached`].
///
/// The caller that finds the slot idle owns the lease inside its future:
/// dropping the future mid-construction releases the lease and wakes
/// waiters. Others register a waker and return `Poll::Pending` — polling
/// never blocks. Publication, release and cancellation wake waiters; a
/// woken waiter takes ownership via the same handoff as the synchronous
/// path, so a cancelled waiter never constructs.
#[allow(clippy::too_many_lines)]
/// Asynchronous singleton lease machine over the value actually stored in
/// the slot (`V`): typed resolution stores `Arc<T>`, the trait-binding
/// fallback stores `Arc<Trait>` directly so both share one cache entry.
pub(crate) fn resolve_singleton_async_cached_values<'a, V, E, B, F>(
    coordinator: &'a Coordinator,
    name: &'static str,
    cache: &'a SingletonSlot,
    build: B,
) -> impl Future<Output = Result<V, ResolveError<E>>> + Send + 'a
where
    V: 'static + Send + Sync + Clone,
    B: FnOnce() -> F + Send + 'a,
    F: Future<Output = Result<V, ResolveError<E>>> + Send + 'a,
{
    let (attempt_owned, identity) = match current_attempt() {
        Some(identity) => (None, identity),
        None => {
            let attempt = coordinator.attempt();
            let identity = attempt.identity();
            (Some(attempt), identity)
        }
    };
    let mut build = Some(build);
    let mut build_fut: Option<Pin<Box<F>>> = None;
    let mut lease: Option<SingletonLease<'a>> = None;
    let mut waiter: Option<SingletonWaiter<'a>> = None;
    let mut edge: Option<WaitEdge> = None;
    let mut edge_lease: Option<LeaseKey> = None;
    let mut finished = false;
    // Kept alive for the whole resolution so dropping the future removes
    // this chain's leftover wait edges, mirroring `AttemptScope`.
    let _attempt_owned = attempt_owned;
    std::future::poll_fn(move |cx| {
        if finished {
            return Poll::Pending;
        }
        let _installed = InstalledAttempt::install(&identity);
        loop {
            if let Some(mut future) = build_fut.take() {
                // The lease lives in the future between polls but guards
                // construction only during this poll; the taken build
                // future is never polled twice.
                let mut lease_guard = lease.take();
                let _frame = lease_guard.as_ref().map(|lease| {
                    enter_constructor(cache as *const SingletonSlot as usize, lease.token)
                });
                let polled = future.as_mut().poll(cx);
                if matches!(polled, Poll::Pending) {
                    lease = lease_guard.take();
                    build_fut = Some(future);
                }
                match polled {
                    Poll::Ready(Ok(value)) => {
                        let arc = value.clone();
                        let mut guard = cache.lock_state();
                        debug_assert!(
                            guard.building
                                && lease_guard
                                    .as_ref()
                                    .is_some_and(|lease| lease.token == guard.owner_token)
                        );
                        let wakers = cache.publish(
                            &mut guard,
                            Box::new(value) as Box<dyn core::any::Any + Send + Sync>,
                        );
                        if let Some(mut lease) = lease_guard.take() {
                            lease.disarm();
                        }
                        cache.condvar.notify_all();
                        drop(guard);
                        for waker in wakers {
                            waker.wake();
                        }
                        finished = true;
                        return Poll::Ready(Ok(arc));
                    }
                    Poll::Ready(Err(error)) => {
                        // Dropping the lease releases only this attempt and
                        // wakes the waiters for a retry.
                        lease_guard = None;
                        waiter = None;
                        edge = None;
                        finished = true;
                        return Poll::Ready(Err(error));
                    }
                    Poll::Pending => return Poll::Pending,
                }
            }

            let mut guard = cache.lock_state();
            if let Some(existing) = guard.value.as_ref() {
                let arc = existing
                    .downcast_ref::<V>()
                    .expect("singleton cache type matches descriptor")
                    .clone();
                drop(guard);
                waiter = None;
                edge = None;
                finished = true;
                return Poll::Ready(Ok(arc));
            }
            if let Some(registered) = &waiter
                && guard.cancelled_waiter_tokens.contains(&registered.token)
            {
                drop(guard);
                waiter = None;
                edge = None;
                finished = true;
                return Poll::Ready(Err(ResolveError::Cancelled { name }));
            }
            if guard.building {
                // Self-wait only when this poll is nested inside the
                // owner's constructor poll (its frame is on this thread's
                // constructor stack). Sibling branches share the parent
                // chain identity but poll sequentially after the owner's
                // frame popped, so they wait instead of falsely cycling.
                if guard.owner_attempt.as_ref().is_some_and(|owner| {
                    owner.is_same(&identity)
                        && in_constructor(cache as *const SingletonSlot as usize, guard.owner_token)
                }) {
                    drop(guard);
                    waiter = None;
                    edge = None;
                    finished = true;
                    return Poll::Ready(Err(ResolveError::Graph {
                        error: graph::DependencyGraphError::Cycle { path: vec![name] },
                    }));
                }
                if waiter.is_none() {
                    guard.next_waiter_token += 1;
                    let token = guard.next_waiter_token;
                    guard.waiters.insert(token, None);
                    waiter = Some(SingletonWaiter { slot: cache, token });
                }
                let token = waiter.as_ref().expect("waiter registered").token;
                guard.waiters.insert(token, Some(cx.waker().clone()));
                if let Some(owner_attempt) = guard.owner_attempt.clone()
                    && !owner_attempt.is_same(&identity)
                {
                    // Refresh a stale edge when the waited-on lease
                    // changes token: track the lease, not just the
                    // attempt, or cycle detection misses this live wait.
                    let current_lease = cache.lease_key(&guard);
                    if edge_lease.is_some_and(|lease| lease != current_lease) {
                        edge = None;
                        edge_lease = None;
                    }
                    if edge.is_none() {
                        match coordinator.wait_for(&identity, &owner_attempt, name, current_lease) {
                            Ok(registered) => {
                                edge = Some(registered);
                                edge_lease = Some(current_lease);
                            }
                            Err(WaitError::Cycle { path }) => {
                                drop(guard);
                                waiter = None;
                                edge = None;
                                edge_lease = None;
                                finished = true;
                                return Poll::Ready(Err(ResolveError::Graph {
                                    error: graph::DependencyGraphError::Cycle { path },
                                }));
                            }
                            Err(WaitError::Foreign) => {}
                        }
                    }
                }
                return Poll::Pending;
            }

            // The slot is idle: become the constructing owner under the
            // lock already held, ending any waiter registration in the same
            // hold (the cancellation check above ran first, so a cancelled
            // waiter never reaches this grant).
            let taken_waiter = waiter.take();
            if let Some(registered) = &taken_waiter {
                guard.waiters.remove(&registered.token);
                guard.cancelled_waiter_tokens.remove(&registered.token);
            }
            let token = SingletonSlot::grant_building_lease(&mut guard);
            lease = Some(SingletonLease {
                slot: cache,
                token,
                armed: true,
            });
            drop(guard);
            drop(taken_waiter);
            edge = None;
            edge_lease = None;
            let make = build.take().expect("singleton constructor runs once");
            build_fut = Some(Box::pin(make()));
            // Loop to poll the construction future in this same poll.
        }
    })
}

/// Typed asynchronous singleton resolution: builds `T` once and shares the
/// resulting `Arc<T>` through the slot (wrapping the value machine above).
pub(crate) fn resolve_singleton_async_cached<'a, T, E, B, F>(
    coordinator: &'a Coordinator,
    name: &'static str,
    cache: &'a SingletonSlot,
    build: B,
) -> impl Future<Output = Result<Arc<T>, ResolveError<E>>> + Send + 'a
where
    T: 'static + Send + Sync,
    B: FnOnce() -> F + Send + 'a,
    F: Future<Output = Result<T, ResolveError<E>>> + Send + 'a,
{
    let build = move || {
        let inner = build();
        async move { inner.await.map(|value| Arc::new(value)) }
    };
    resolve_singleton_async_cached_values::<Arc<T>, E, _, _>(coordinator, name, cache, build)
}

#[cfg(test)]
mod tests {
    use crate::singleton_slot::SingletonSlot;
    use crate::wait_edges::Coordinator;

    #[test]
    fn async_waiter_refreshes_edge_to_replacement_owner() {
        use super::resolve_singleton_async_cached_values;
        use crate::wait_edges::{AttemptScope, LeaseKey, WaitError, current_attempt};
        use std::future::Future;
        use std::pin::Pin;
        use std::sync::Arc;
        use std::task::{Context, Poll, Waker};

        async fn pending_build() -> Result<Arc<u32>, crate::ResolveError<std::convert::Infallible>>
        {
            std::future::pending().await
        }

        fn poll_pending<F: Future>(future: &mut Pin<Box<F>>) {
            match future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
            {
                Poll::Pending => {}
                Poll::Ready(_) => panic!("gated build must stay pending"),
            }
        }

        let coordinator = Coordinator::new();
        let slot = SingletonSlot::new();

        let (id_a, mut owner_a) = {
            let _scope = AttemptScope::enter(&coordinator);
            (
                current_attempt().expect("attempt a"),
                Box::pin(resolve_singleton_async_cached_values(
                    &coordinator,
                    "svc",
                    &slot,
                    pending_build,
                )),
            )
        };
        poll_pending(&mut owner_a);

        let (id_b, mut waiter_b) = {
            let _scope = AttemptScope::enter(&coordinator);
            (
                current_attempt().expect("attempt b"),
                Box::pin(resolve_singleton_async_cached_values(
                    &coordinator,
                    "svc",
                    &slot,
                    pending_build,
                )),
            )
        };
        poll_pending(&mut waiter_b);

        drop(owner_a);

        let (id_c, mut owner_c) = {
            let _scope = AttemptScope::enter(&coordinator);
            (
                current_attempt().expect("attempt c"),
                Box::pin(resolve_singleton_async_cached_values(
                    &coordinator,
                    "svc",
                    &slot,
                    pending_build,
                )),
            )
        };
        poll_pending(&mut owner_c);
        drop(id_a);

        poll_pending(&mut waiter_b);

        let res = coordinator.wait_for(&id_c, &id_b, "svc", LeaseKey { slot: 0, token: 0 });
        assert!(
            matches!(res, Err(WaitError::Cycle { .. })),
            "waiter edge must have refreshed to the replacement owner"
        );
        drop(owner_c);
    }
}
