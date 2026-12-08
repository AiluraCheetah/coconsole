//! Transient reentrancy bound (issue #233).
//!
//! A transient constructor that re-enters resolution of its own service
//! without a declared dependency bypasses the static graph validation: the
//! declared graph is acyclic, so every nested `resolve_transient` passes
//! validation and recurses. Resolution must instead return a typed cycle
//! error once the depth bound is exceeded, never overflow the stack.

use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole_container::{
    ConstructorMode, DependencyGraphError, FrozenServices, ResolveError, ServiceDescriptor,
    ServiceIdentity, ServiceLifetime, Services,
};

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
