//! Async singleton wakeup, cycle, and panic-release regressions with real
//! counting wakers and manually interleaved polls.
use coconsole_container::{
    ConstructorMode, DependencyGraphError, ErasedAsyncFuture, ErasedAsyncServiceInvoker,
    ErasedConstructorError, ErasedInvokeError, FrozenServices, ResolveError, ServiceDescriptor,
    ServiceIdentity, ServiceLifetime, Services, erase_dependency_error,
};
use std::{
    any::Any,
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    task::{Context, Poll, Wake, Waker},
};

struct Counter(Mutex<usize>);
impl Wake for Counter {
    fn wake(self: Arc<Self>) {
        *self.0.lock().unwrap() += 1;
    }
    fn wake_by_ref(self: &Arc<Self>) {
        *self.0.lock().unwrap() += 1;
    }
}
fn counting() -> (Arc<Counter>, Waker) {
    let c = Arc::new(Counter(Mutex::new(0)));
    let w = Waker::from(c.clone());
    (c, w)
}
fn wakes(c: &Arc<Counter>) -> usize {
    *c.0.lock().unwrap()
}

#[derive(Debug)]
struct Shared(u32);

struct Gate {
    open: Mutex<bool>,
    waker: Mutex<Option<Waker>>,
}
impl Gate {
    fn wait(&self) -> impl Future<Output = ()> + '_ {
        std::future::poll_fn(|cx| {
            if *self.open.lock().unwrap() {
                Poll::Ready(())
            } else {
                *self.waker.lock().unwrap() = Some(cx.waker().clone());
                Poll::Pending
            }
        })
    }
    fn open(&self) {
        *self.open.lock().unwrap() = true;
        if let Some(w) = self.waker.lock().unwrap().take() {
            w.wake();
        }
    }
    fn reset(&self) {
        *self.open.lock().unwrap() = false;
        *self.waker.lock().unwrap() = None;
    }
}
static GATE: Gate = Gate {
    open: Mutex::new(false),
    waker: Mutex::new(None),
};
static BUILDS: AtomicUsize = AtomicUsize::new(0);
static FAIL_FIRST: AtomicBool = AtomicBool::new(false);

fn build_placeholder() -> Pin<Box<dyn Future<Output = Shared> + Send>> {
    Box::pin(async { Shared(0) })
}

fn register_singleton(
    services: &mut Services,
    id: ServiceIdentity<Shared>,
    invoker: ErasedAsyncServiceInvoker,
) {
    services
        .register(
            ServiceDescriptor::generated(
                id,
                ServiceLifetime::Singleton,
                ConstructorMode::Async,
                &[],
                build_placeholder as fn() -> Pin<Box<dyn Future<Output = Shared> + Send>>,
            )
            .with_erased_async_invoker(invoker),
        )
        .unwrap();
}

const GATED_ID: ServiceIdentity<Shared> = ServiceIdentity::new("probe_gated");
const PANIC_ID: ServiceIdentity<Shared> = ServiceIdentity::new("probe_panic");
const SELF_ID: ServiceIdentity<Shared> = ServiceIdentity::new("probe_self");
const A_ID: ServiceIdentity<Shared> = ServiceIdentity::new("probe_a");
const B_ID: ServiceIdentity<Shared> = ServiceIdentity::new("probe_b");

fn erase_gated<'a>(_s: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
    Box::pin(async move {
        BUILDS.fetch_add(1, Ordering::SeqCst);
        GATE.wait().await;
        Ok(Box::new(Shared(9)) as Box<dyn Any>)
    })
}
fn erase_failfirst<'a>(_s: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
    Box::pin(async move {
        BUILDS.fetch_add(1, Ordering::SeqCst);
        GATE.wait().await;
        if FAIL_FIRST.swap(false, Ordering::SeqCst) {
            Err(ErasedInvokeError::Constructor(
                Box::new(std::io::Error::other("first attempt refused")) as Box<dyn Any>,
            ))
        } else {
            Ok(Box::new(Shared(9)) as Box<dyn Any>)
        }
    })
}
fn erase_panic_first<'a>(_s: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
    Box::pin(async move {
        let n = BUILDS.fetch_add(1, Ordering::SeqCst) + 1;
        if n == 1 {
            GATE.wait().await;
            panic!("probe ctor boom");
        }
        Ok(Box::new(Shared(5)) as Box<dyn Any>)
    })
}
fn erase_self<'a>(services: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
    Box::pin(async move {
        BUILDS.fetch_add(1, Ordering::SeqCst);
        let _inner = services
            .resolve_singleton_erased_async(SELF_ID)
            .await
            .map_err(|e| ErasedInvokeError::Dependency(erase_dependency_error("probe_self", e)))?;
        Ok(Box::new(Shared(1)) as Box<dyn Any>)
    })
}
static A_BUILDS: AtomicUsize = AtomicUsize::new(0);
static B_BUILDS: AtomicUsize = AtomicUsize::new(0);
fn erase_a<'a>(services: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
    Box::pin(async move {
        A_BUILDS.fetch_add(1, Ordering::SeqCst);
        GATE.wait().await;
        let b = services
            .resolve_singleton_erased_async(B_ID)
            .await
            .map_err(|e| ErasedInvokeError::Dependency(erase_dependency_error("probe_b", e)))?;
        Ok(Box::new(Shared(b.0 + 1)) as Box<dyn Any>)
    })
}
fn erase_b<'a>(services: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
    Box::pin(async move {
        B_BUILDS.fetch_add(1, Ordering::SeqCst);
        let a = services
            .resolve_singleton_erased_async(A_ID)
            .await
            .map_err(|e| ErasedInvokeError::Dependency(erase_dependency_error("probe_a", e)))?;
        Ok(Box::new(Shared(a.0 + 1)) as Box<dyn Any>)
    })
}

fn poll_with<F: Future>(f: &mut Pin<Box<F>>, w: &Waker) -> Poll<F::Output> {
    f.as_mut().poll(&mut Context::from_waker(w))
}

/// Whether `error`'s erased source chain carries a graph cycle.
fn erased_error_has_cycle(error: &ResolveError<ErasedConstructorError>) -> bool {
    chain_has_cycle(error)
}

fn chain_has_cycle(error: &(dyn std::error::Error + 'static)) -> bool {
    if let Some(resolution) = error.downcast_ref::<ResolveError<ErasedConstructorError>>() {
        return match resolution {
            ResolveError::Graph { error } => {
                matches!(error, DependencyGraphError::Cycle { .. })
            }
            ResolveError::Dependency(e) | ResolveError::Constructor(e) => chain_has_cycle(e),
            _ => false,
        };
    }
    match error.source() {
        Some(source) => chain_has_cycle(source),
        None => false,
    }
}

#[test]
fn wakeup_cycles_and_panic_release_scenarios() {
    // P1+P5: interleaved single-threaded, publish wake delivered to waiter.
    {
        GATE.reset();
        BUILDS.store(0, Ordering::SeqCst);
        let mut services = Services::new();
        register_singleton(
            &mut services,
            GATED_ID,
            erase_gated as ErasedAsyncServiceInvoker,
        );
        let reg = services.freeze();
        let (oc, ow) = counting();
        let (wc, ww) = counting();
        let mut owner = Box::pin(reg.resolve_singleton_erased_async(GATED_ID));
        let mut waiter = Box::pin(reg.resolve_singleton_erased_async(GATED_ID));
        assert!(
            matches!(poll_with(&mut owner, &ow), Poll::Pending),
            "P1 owner pending"
        );
        assert_eq!(BUILDS.load(Ordering::SeqCst), 1, "P1 builds");
        assert!(
            matches!(poll_with(&mut waiter, &ww), Poll::Pending),
            "P1 waiter pending (no block)"
        );
        assert_eq!(BUILDS.load(Ordering::SeqCst), 1, "P1 waiter did not build");
        assert_eq!(wakes(&wc), 0, "P1 waiter not woken early");
        GATE.open();
        assert!(wakes(&oc) >= 1, "P1 gate woke owner, got {}", wakes(&oc));
        let arc1 = match poll_with(&mut owner, &ow) {
            Poll::Ready(Ok(v)) => v,
            _ => panic!("P1 owner ready"),
        };
        assert!(
            wakes(&wc) >= 1,
            "P1 PUBLISH WAKE delivered to waiter, got {}",
            wakes(&wc)
        );
        let arc2 = match poll_with(&mut waiter, &ww) {
            Poll::Ready(Ok(v)) => v,
            _ => panic!("P1 waiter ready"),
        };
        assert!(Arc::ptr_eq(&arc1, &arc2), "P1 shared");
        assert_eq!(arc1.0, 9);
    }
    // P2: owner drop releases lease and wakes waiter; waiter retries as owner.
    {
        GATE.reset();
        BUILDS.store(0, Ordering::SeqCst);
        let mut services = Services::new();
        register_singleton(
            &mut services,
            GATED_ID,
            erase_gated as ErasedAsyncServiceInvoker,
        );
        let reg = services.freeze();
        let (_oc, ow) = counting();
        let (wc, ww) = counting();
        let mut owner = Box::pin(reg.resolve_singleton_erased_async(GATED_ID));
        let mut waiter = Box::pin(reg.resolve_singleton_erased_async(GATED_ID));
        assert!(
            matches!(poll_with(&mut owner, &ow), Poll::Pending),
            "P2 owner pending"
        );
        assert!(
            matches!(poll_with(&mut waiter, &ww), Poll::Pending),
            "P2 waiter pending"
        );
        drop(owner);
        assert!(
            wakes(&wc) >= 1,
            "P2 LEASE-RELEASE WAKE on owner drop, got {}",
            wakes(&wc)
        );
        assert!(
            matches!(poll_with(&mut waiter, &ww), Poll::Pending),
            "P2 waiter became owner, gate closed"
        );
        assert_eq!(BUILDS.load(Ordering::SeqCst), 2, "P2 retry build");
        GATE.open();
        match poll_with(&mut waiter, &ww) {
            Poll::Ready(Ok(v)) => assert_eq!(v.0, 9),
            _ => panic!("P2 waiter ready after open"),
        }
    }
    // P4: owner error wakes both waiters; one retries and succeeds, other shares.
    {
        GATE.reset();
        BUILDS.store(0, Ordering::SeqCst);
        FAIL_FIRST.store(true, Ordering::SeqCst);
        let mut services = Services::new();
        register_singleton(
            &mut services,
            GATED_ID,
            erase_failfirst as ErasedAsyncServiceInvoker,
        );
        let reg = services.freeze();
        let (_oc, ow) = counting();
        let (c1, w1) = counting();
        let (c2, w2) = counting();
        let mut owner = Box::pin(reg.resolve_singleton_erased_async(GATED_ID));
        let mut wait1 = Box::pin(reg.resolve_singleton_erased_async(GATED_ID));
        let mut wait2 = Box::pin(reg.resolve_singleton_erased_async(GATED_ID));
        assert!(
            matches!(poll_with(&mut owner, &ow), Poll::Pending),
            "P4 owner pending"
        );
        assert!(
            matches!(poll_with(&mut wait1, &w1), Poll::Pending),
            "P4 w1 pending"
        );
        assert!(
            matches!(poll_with(&mut wait2, &w2), Poll::Pending),
            "P4 w2 pending"
        );
        GATE.open();
        match poll_with(&mut owner, &ow) {
            Poll::Ready(Err(ResolveError::Constructor(_))) => {}
            other => panic!(
                "P4 owner should fail with Constructor, pending={}",
                matches!(other, Poll::Pending)
            ),
        }
        assert!(
            wakes(&c1) >= 1,
            "P4 ERROR-RELEASE WAKE w1, got {}",
            wakes(&c1)
        );
        assert!(
            wakes(&c2) >= 1,
            "P4 ERROR-RELEASE WAKE w2, got {}",
            wakes(&c2)
        );
        let v1 = match poll_with(&mut wait1, &w1) {
            Poll::Ready(Ok(v)) => v,
            _ => panic!("P4 w1 retry ready"),
        };
        let v2 = match poll_with(&mut wait2, &w2) {
            Poll::Ready(Ok(v)) => v,
            _ => panic!("P4 w2 ready"),
        };
        assert!(Arc::ptr_eq(&v1, &v2), "P4 shared after retry");
        assert_eq!(BUILDS.load(Ordering::SeqCst), 2, "P4 builds=failed+retry");
    }
    // P6: reentrant self-resolution -> Ready cycle error, never Pending; lease reusable.
    {
        BUILDS.store(0, Ordering::SeqCst);
        let mut services = Services::new();
        register_singleton(
            &mut services,
            SELF_ID,
            erase_self as ErasedAsyncServiceInvoker,
        );
        let reg = services.freeze();
        let (_c, w) = counting();
        let mut fut = Box::pin(reg.resolve_singleton_erased_async(SELF_ID));
        match poll_with(&mut fut, &w) {
            Poll::Ready(Err(e)) => assert!(
                matches!(e, ResolveError::Dependency(_)) && erased_error_has_cycle(&e),
                "P6 err must carry a graph cycle: {e}"
            ),
            Poll::Pending => panic!("P6 DEADLOCK: self-resolution returned Pending"),
            Poll::Ready(Ok(_)) => panic!("P6 unexpected Ok"),
        }
        drop(fut);
        let mut fut2 = Box::pin(reg.resolve_singleton_erased_async(SELF_ID));
        match poll_with(&mut fut2, &w) {
            Poll::Ready(Err(e)) => assert!(
                erased_error_has_cycle(&e),
                "P6 retry err must carry a graph cycle: {e}"
            ),
            Poll::Pending => panic!("P6 DEADLOCK on retry"),
            Poll::Ready(Ok(_)) => panic!("P6 unexpected Ok on retry"),
        }
        assert_eq!(
            BUILDS.load(Ordering::SeqCst),
            2,
            "P6 lease released, failure not cached"
        );
    }
    // P7b: two interleaved chains cross-waiting A<->B -> both Ready Err, no hang.
    {
        GATE.reset();
        A_BUILDS.store(0, Ordering::SeqCst);
        B_BUILDS.store(0, Ordering::SeqCst);
        let mut services = Services::new();
        register_singleton(&mut services, A_ID, erase_a as ErasedAsyncServiceInvoker);
        register_singleton(&mut services, B_ID, erase_b as ErasedAsyncServiceInvoker);
        let reg = services.freeze();
        let (_ca, wa) = counting();
        let (cb, wb) = counting();
        let mut fa = Box::pin(reg.resolve_singleton_erased_async(A_ID));
        let mut fb = Box::pin(reg.resolve_singleton_erased_async(B_ID));
        assert!(
            matches!(poll_with(&mut fa, &wa), Poll::Pending),
            "P7 A pending at gate"
        );
        assert!(
            matches!(poll_with(&mut fb, &wb), Poll::Pending),
            "P7 B pending waiting on A"
        );
        GATE.open();
        match poll_with(&mut fa, &wa) {
            Poll::Ready(Err(e)) => assert!(
                matches!(e, ResolveError::Dependency(_)) && erased_error_has_cycle(&e),
                "P7 A err must carry a graph cycle: {e}"
            ),
            Poll::Pending => panic!("P7 DEADLOCK: A pending after gate open"),
            Poll::Ready(Ok(_)) => panic!("P7 A unexpected Ok"),
        }
        assert!(
            wakes(&cb) >= 1,
            "P7 A failure woke B waiter, got {}",
            wakes(&cb)
        );
        match poll_with(&mut fb, &wb) {
            Poll::Ready(Err(e)) => assert!(
                matches!(e, ResolveError::Dependency(_)) && erased_error_has_cycle(&e),
                "P7 B err must carry a graph cycle: {e}"
            ),
            Poll::Pending => panic!("P7 DEADLOCK: B pending after A failed"),
            Poll::Ready(Ok(_)) => panic!("P7 B unexpected Ok"),
        }
        assert_eq!(
            (
                A_BUILDS.load(Ordering::SeqCst),
                B_BUILDS.load(Ordering::SeqCst)
            ),
            (2, 1),
            "P7 build counts"
        );
    }
    // P11: panicking ctor poll; the lease guard held only during the poll
    // must release on unwind, so a waiter builds BEFORE the owner future is
    // dropped.
    {
        BUILDS.store(0, Ordering::SeqCst);
        let mut services = Services::new();
        register_singleton(
            &mut services,
            PANIC_ID,
            erase_panic_first as ErasedAsyncServiceInvoker,
        );
        let reg = services.freeze();
        let (_oc, ow) = counting();
        let (wc, ww) = counting();
        let mut owner = Box::pin(reg.resolve_singleton_erased_async(PANIC_ID));
        let mut waiter = Box::pin(reg.resolve_singleton_erased_async(PANIC_ID));
        GATE.reset();
        // Owner parks on the gate (lease held, build counted); waiter parks.
        assert!(
            matches!(poll_with(&mut owner, &ow), Poll::Pending),
            "P11 owner parks"
        );
        assert!(
            matches!(poll_with(&mut waiter, &ww), Poll::Pending),
            "P11 waiter parks"
        );
        GATE.open();
        let r =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| poll_with(&mut owner, &ow)));
        assert!(r.is_err(), "P11 owner poll panics");
        assert_eq!(BUILDS.load(Ordering::SeqCst), 1, "P11 one panicked build");
        // The panic must have released the lease during unwind: the waiter
        // was woken and builds now. (The panicked owner future itself is
        // never polled again.)
        assert!(
            wakes(&wc) >= 1,
            "P11 panic unwind woke waiter, got {}",
            wakes(&wc)
        );
        match poll_with(&mut waiter, &ww) {
            Poll::Ready(Ok(v)) => assert_eq!(v.0, 5),
            Poll::Pending => panic!("P11 waiter still pending after panic release (deadlock)"),
            Poll::Ready(Err(e)) => panic!("P11 waiter READY ERR display={e}"),
        }
        assert_eq!(
            BUILDS.load(Ordering::SeqCst),
            2,
            "P11 builds after panic-release build"
        );
        drop(owner);
        assert_eq!(BUILDS.load(Ordering::SeqCst), 2, "P11 builds");
        let mut third = Box::pin(reg.resolve_singleton_erased_async(PANIC_ID));
        match poll_with(&mut third, &ww) {
            Poll::Ready(Ok(v)) => assert_eq!(v.0, 5),
            _ => panic!("P11 cached ready"),
        }
        assert_eq!(BUILDS.load(Ordering::SeqCst), 2, "P11 cached, no rebuild");
    }
    // P12: publishing X retires the Y->Z wait edge. Z builds X, Y waits on X;
    // after X publishes, Z resolves Y before Y is polled again — no stale
    // edge may turn that into a false cycle. Control: poll Y first.
    {
        const X_ID: ServiceIdentity<Shared> = ServiceIdentity::new("probe_x");
        const Y_ID: ServiceIdentity<Shared> = ServiceIdentity::new("probe_y");
        const Z_ID: ServiceIdentity<Shared> = ServiceIdentity::new("probe_z");
        static X_GATE: Gate = Gate {
            open: Mutex::new(false),
            waker: Mutex::new(None),
        };
        fn erase_x<'a>(_s: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
            Box::pin(async move {
                X_GATE.wait().await;
                Ok(Box::new(Shared(1)) as Box<dyn Any>)
            })
        }
        fn erase_y<'a>(services: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
            Box::pin(async move {
                let x = services
                    .resolve_singleton_erased_async(X_ID)
                    .await
                    .map_err(|e| ErasedInvokeError::Dependency(erase_dependency_error("x", e)))?;
                Ok(Box::new(Shared(x.0 + 1)) as Box<dyn Any>)
            })
        }
        fn erase_z<'a>(services: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
            Box::pin(async move {
                let x = services
                    .resolve_singleton_erased_async(X_ID)
                    .await
                    .map_err(|e| ErasedInvokeError::Dependency(erase_dependency_error("x", e)))?;
                let y = services
                    .resolve_singleton_erased_async(Y_ID)
                    .await
                    .map_err(|e| ErasedInvokeError::Dependency(erase_dependency_error("y", e)))?;
                Ok(Box::new(Shared(x.0 + y.0)) as Box<dyn Any>)
            })
        }
        for poll_y_first in [false, true] {
            X_GATE.reset();
            let mut services = Services::new();
            register_singleton(&mut services, X_ID, erase_x as ErasedAsyncServiceInvoker);
            register_singleton(&mut services, Y_ID, erase_y as ErasedAsyncServiceInvoker);
            register_singleton(&mut services, Z_ID, erase_z as ErasedAsyncServiceInvoker);
            let reg = services.freeze();
            let (_cz, wz) = counting();
            let (_cy, wy) = counting();
            let mut fz = Box::pin(reg.resolve_singleton_erased_async(Z_ID));
            let mut fy = Box::pin(reg.resolve_singleton_erased_async(Y_ID));
            assert!(
                matches!(poll_with(&mut fz, &wz), Poll::Pending),
                "P12 Z parks on X"
            );
            assert!(
                matches!(poll_with(&mut fy, &wy), Poll::Pending),
                "P12 Y waits on X"
            );
            X_GATE.open();
            if poll_y_first {
                // Control schedule: poll Y after X's gate opens but before
                // Z polls to build/publish X, so Y still waits on X here.
                assert!(
                    matches!(poll_with(&mut fy, &wy), Poll::Pending),
                    "P12 control Y still waits on X before Z polls"
                );
            }
            assert!(
                matches!(poll_with(&mut fz, &wz), Poll::Pending),
                "P12 Z built X, waits Y"
            );
            let y_ready = poll_with(&mut fy, &wy);
            match y_ready {
                Poll::Ready(Ok(v)) => {
                    assert_eq!(v.0, 2, "P12 Y value");
                }
                other => panic!(
                    "P12 Y not ready: pending={}",
                    matches!(other, Poll::Pending)
                ),
            }
            match poll_with(&mut fz, &wz) {
                Poll::Ready(Ok(v)) => assert_eq!(v.0, 3, "P12 Z value"),
                Poll::Pending => panic!("P12 Z pending (stale edge deadlock)"),
                Poll::Ready(Err(e)) => panic!("P12 Z false cycle: {e}"),
            }
            // Both futures completed above; dropping them ends the scenario.
        }
    }
    let _ = std::mem::size_of::<ResolveError<ErasedInvokeError>>();
}

static SIB_GATE: Gate = Gate {
    open: Mutex::new(false),
    waker: Mutex::new(None),
};
static SIB_BUILDS: AtomicUsize = AtomicUsize::new(0);

const SIB_X_ID: ServiceIdentity<Shared> = ServiceIdentity::new("probe_sib_x");
const SIB_P_ID: ServiceIdentity<Shared> = ServiceIdentity::new("probe_sib_p");

fn erase_sib_x<'a>(_s: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
    Box::pin(async move {
        SIB_BUILDS.fetch_add(1, Ordering::SeqCst);
        SIB_GATE.wait().await;
        Ok(Box::new(Shared(3)) as Box<dyn Any>)
    })
}

fn erase_sib_parent<'a>(services: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
    Box::pin(async move {
        let mut f1 = Box::pin(services.resolve_singleton_erased_async(SIB_X_ID));
        let mut f2 = Box::pin(services.resolve_singleton_erased_async(SIB_X_ID));
        let mut v1: Option<u32> = None;
        let mut v2: Option<u32> = None;
        std::future::poll_fn(|cx| {
            if v1.is_none() {
                match f1.as_mut().poll(cx) {
                    Poll::Ready(Ok(v)) => v1 = Some(v.0),
                    Poll::Ready(Err(e)) => {
                        return Poll::Ready(Err(ErasedInvokeError::Dependency(
                            erase_dependency_error("sib_x", e),
                        )));
                    }
                    Poll::Pending => {}
                }
            }
            if v2.is_none() {
                match f2.as_mut().poll(cx) {
                    Poll::Ready(Ok(v)) => v2 = Some(v.0),
                    Poll::Ready(Err(e)) => {
                        return Poll::Ready(Err(ErasedInvokeError::Dependency(
                            erase_dependency_error("sib_x", e),
                        )));
                    }
                    Poll::Pending => return Poll::Pending,
                }
            }
            match (v1, v2) {
                (Some(_), Some(_)) => Poll::Ready(Ok(())),
                _ => Poll::Pending,
            }
        })
        .await?;
        Ok(Box::new(Shared(v1.unwrap() + v2.unwrap())) as Box<dyn Any>)
    })
}

#[test]
fn sibling_polls_of_same_singleton_under_one_parent_do_not_false_cycle() {
    SIB_GATE.reset();
    SIB_BUILDS.store(0, Ordering::SeqCst);
    let mut services = Services::new();
    register_singleton(
        &mut services,
        SIB_X_ID,
        erase_sib_x as ErasedAsyncServiceInvoker,
    );
    register_singleton(
        &mut services,
        SIB_P_ID,
        erase_sib_parent as ErasedAsyncServiceInvoker,
    );
    let reg = services.freeze();
    let (_c, w) = counting();
    let mut parent = Box::pin(reg.resolve_singleton_erased_async(SIB_P_ID));
    assert!(
        matches!(poll_with(&mut parent, &w), Poll::Pending),
        "sibling branches park instead of falsely cycling"
    );
    assert_eq!(SIB_BUILDS.load(Ordering::SeqCst), 1, "one sibling builds");
    SIB_GATE.open();
    match poll_with(&mut parent, &w) {
        Poll::Ready(Ok(v)) => assert_eq!(v.0, 6, "both siblings share the built value"),
        Poll::Pending => panic!("parent pending after gate opened"),
        Poll::Ready(Err(e)) => panic!("parent failed: {e}"),
    }
    assert_eq!(SIB_BUILDS.load(Ordering::SeqCst), 1);
}
