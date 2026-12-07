//! Transient resolution (issue #134 / 04.06).
//!
//! Proves owned transient resolution through the frozen registry: separate
//! requests produce separately constructed values, unrequested transients are
//! not constructed, and constructor failures reach the caller with no fallback
//! instance.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole_container::{
    ConstructorMode, ResolveError, ServiceDescriptor, ServiceIdentity, ServiceLifetime, Services,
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
