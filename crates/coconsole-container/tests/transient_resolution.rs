//! Transient resolution.
//!
//! Covers owned transient resolution through the frozen registry: separate
//! requests produce separately constructed values, unrequested transients are
//! not constructed, constructor failures reach the caller with no fallback
//! instance, and a self-reentrant constructor fails as a typed cycle via
//! the runtime depth bound instead of overflowing the stack.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole_container::{
    ConstructorMode, DependencyGraphError, FrozenServices, ResolveError, ServiceDescriptor,
    ServiceIdentity, ServiceLifetime, Services,
};

struct Local {
    id: usize,
    // Non-Send, non-Clone marker proving the local path does not require
    // Send/Sync/Clone.
    _marker: Rc<Cell<usize>>,
}

static NEXT: AtomicUsize = AtomicUsize::new(0);
static BUILDS: AtomicUsize = AtomicUsize::new(0);

fn build_local() -> Local {
    let id = NEXT.fetch_add(1, Ordering::SeqCst) + 1;
    BUILDS.fetch_add(1, Ordering::SeqCst);
    Local {
        id,
        _marker: Rc::new(Cell::new(id)),
    }
}

fn build_broken() -> Result<Local, &'static str> {
    BUILDS.fetch_add(1, Ordering::SeqCst);
    Err("boom")
}

#[test]
fn resolves_owned_transient_separately_and_propagates_constructor_failure() {
    NEXT.store(0, Ordering::SeqCst);
    BUILDS.store(0, Ordering::SeqCst);

    const LOCAL_ID: ServiceIdentity<Local> = ServiceIdentity::new("local");
    const BROKEN_ID: ServiceIdentity<Local> = ServiceIdentity::new("broken");
    const UNREQUESTED_ID: ServiceIdentity<Local> = ServiceIdentity::new("unrequested");

    let local_desc = ServiceDescriptor::generated(
        LOCAL_ID,
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        &[],
        build_local as fn() -> Local,
    );
    let broken_desc = ServiceDescriptor::generated(
        BROKEN_ID,
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        &[],
        build_broken as fn() -> Result<Local, &'static str>,
    );
    let unrequested_desc = ServiceDescriptor::generated(
        UNREQUESTED_ID,
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        &[],
        build_local as fn() -> Local,
    );

    let mut services = Services::new();
    services.register(local_desc).unwrap();
    services.register(broken_desc).unwrap();
    services.register(unrequested_desc).unwrap();
    let registry = services.freeze();

    // An unrequested transient remains unconstructed (freeze/register did not
    // construct it either).
    assert_eq!(BUILDS.load(Ordering::SeqCst), 0);

    let a = registry
        .resolve_transient::<Local, fn() -> Local>(LOCAL_ID)
        .expect("local transient resolves");
    let b = registry
        .resolve_transient::<Local, fn() -> Local>(LOCAL_ID)
        .expect("second local transient resolves");

    // Separate requests produce separately constructed values.
    assert_eq!(a.id, 1);
    assert_eq!(b.id, 2);
    assert_ne!(a._marker.as_ptr(), b._marker.as_ptr());

    // The unrequested transient is still unconstructed.
    assert_eq!(BUILDS.load(Ordering::SeqCst), 2);

    // A constructor error reaches the caller with no fallback instance.
    let Err(err) =
        registry.resolve_transient::<Local, fn() -> Result<Local, &'static str>>(BROKEN_ID)
    else {
        panic!("broken constructor must fail");
    };
    assert!(matches!(err, ResolveError::Constructor("boom")));
    assert_eq!(BUILDS.load(Ordering::SeqCst), 3);
}

const SELF_ID: ServiceIdentity<u32> = ServiceIdentity::new("self-reentrant");

static ENTRIES: AtomicUsize = AtomicUsize::new(0);

type SelfCtor = fn(&FrozenServices) -> Result<u32, ResolveError<std::convert::Infallible>>;

/// Unwrap one [`ResolveError::Constructor`] layer.
///
/// Each nested resolution wraps the inner constructor's error once
/// (`into_resolve_error`); peeling exactly one layer per level mirrors how
/// generated invokers propagate dependency failures outward.
fn peel_one(
    error: ResolveError<ResolveError<std::convert::Infallible>>,
) -> ResolveError<std::convert::Infallible> {
    match error {
        ResolveError::Graph { error } => ResolveError::Graph { error },
        ResolveError::Constructor(inner) => inner,
        ResolveError::Dependency(inner) => inner,
        ResolveError::Missing { name } => ResolveError::Missing { name },
        ResolveError::TypeMismatch { name } => ResolveError::TypeMismatch { name },
        ResolveError::LifetimeMismatch { name, found } => {
            ResolveError::LifetimeMismatch { name, found }
        }
        ResolveError::ModeMismatch { name, found } => ResolveError::ModeMismatch { name, found },
        ResolveError::Cancelled { name } => ResolveError::Cancelled { name },
    }
}

fn build_self_reentrant(
    services: &FrozenServices,
) -> Result<u32, ResolveError<std::convert::Infallible>> {
    ENTRIES.fetch_add(1, Ordering::SeqCst);
    // The constructor re-resolves its own service instead of returning a
    // value. With no declared dependency, the static graph stays acyclic,
    // so only the runtime depth bound can stop the chain.
    match services.resolve_transient::<u32, SelfCtor>(SELF_ID) {
        Ok(value) => Ok(value),
        Err(error) => Err(peel_one(error)),
    }
}

#[test]
fn self_reentrant_transient_fails_as_cycle_instead_of_overflowing() {
    ENTRIES.store(0, Ordering::SeqCst);

    let descriptor = ServiceDescriptor::generated(
        SELF_ID,
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        &[],
        build_self_reentrant as SelfCtor,
    );
    let mut services = Services::new();
    services.register(descriptor).unwrap();
    let registry = services.freeze();

    // Static validation alone cannot see this cycle: nothing is declared.
    assert!(registry.validate().is_ok());

    let result = registry.resolve_transient::<u32, SelfCtor>(SELF_ID);

    // The reentrant chain must terminate with a typed cycle error, not a
    // stack overflow (which would abort the whole test process).
    let Err(err) = result else {
        panic!("self-reentrant transient must fail, got Ok");
    };
    assert!(
        matches!(
            err,
            ResolveError::Graph {
                error: DependencyGraphError::Cycle { .. }
            } | ResolveError::Constructor(ResolveError::Graph {
                error: DependencyGraphError::Cycle { .. }
            })
        ),
        "expected a graph cycle error, got {err:?}"
    );
    // The constructor ran a bounded number of times before the guard fired.
    let entries = ENTRIES.load(Ordering::SeqCst);
    assert!(
        entries > 0 && entries < 10_000,
        "resolution must be bounded, constructor entered {entries} times"
    );
}
