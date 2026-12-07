//! Public declaration and resolution of singleton trait bindings.

use std::{error::Error, io, rc::Rc, sync::Arc};

use coconsole::{ResolveError, ServiceRegistrationError, Services, singleton};

trait Read {
    fn value(&self) -> u8;
}

struct Local(Rc<u8>);

impl Read for Local {
    fn value(&self) -> u8 {
        *self.0
    }
}

#[singleton(bind(reader = dyn Read))]
fn local() -> Local {
    Local(Rc::new(7))
}

#[singleton(bind(reader = dyn Read))]
fn other() -> Local {
    local()
}

#[singleton(bind(duplicate = dyn Read, duplicate = dyn Read))]
fn conflicting_aliases() -> Local {
    local()
}

#[singleton(bind(local_collision = dyn Read))]
fn local_collision() -> Local {
    local()
}

#[singleton]
fn reader() -> Local {
    local()
}

#[test]
fn declarative_trait_and_concrete_share_the_same_allocation_in_both_orders() {
    for trait_first in [true, false] {
        let mut services = Services::new();
        services.register(local::SERVICE).unwrap();
        let registry = services.freeze();

        let concrete = || {
            registry
                .resolve_singleton::<_, fn() -> Local>(local::SERVICE.identity())
                .unwrap()
        };
        let binding = || {
            registry
                .resolve_singleton_trait::<dyn Read>("reader")
                .unwrap()
        };
        let (original, view) = if trait_first {
            let view = binding();
            (concrete(), view)
        } else {
            (concrete(), binding())
        };
        assert_eq!(view.value(), 7);
        let original: Arc<dyn Read> = original;
        assert!(Arc::ptr_eq(&original, &view));
        assert!(Arc::ptr_eq(
            &view,
            &registry
                .resolve_optional_singleton_trait::<dyn Read>("reader")
                .unwrap()
                .unwrap()
        ));
    }
}

#[test]
fn aliases_share_one_namespace_and_failed_registration_is_atomic() {
    let mut services = Services::new();
    services.register(local::SERVICE).unwrap();
    for (result, name) in [
        (services.register(other::SERVICE), "reader"),
        (services.register(reader::SERVICE), "reader"),
        (services.register(conflicting_aliases::SERVICE), "duplicate"),
        (
            services.register(local_collision::SERVICE),
            "local_collision",
        ),
    ] {
        assert_eq!(result, Err(ServiceRegistrationError::Duplicate { name }));
    }
    for name in [
        "other",
        "duplicate",
        "conflicting_aliases",
        "local_collision",
    ] {
        assert!(!services.contains(name));
    }
    assert_eq!(services.len(), 2);
    let registry = services.freeze();
    assert_eq!(registry.len(), 2);
    assert!(registry.contains("reader"));

    let mut concrete_first = Services::new();
    concrete_first.register(reader::SERVICE).unwrap();
    assert_eq!(
        concrete_first.register(local::SERVICE),
        Err(ServiceRegistrationError::Duplicate { name: "reader" })
    );
    assert!(!concrete_first.contains("local"));
}

#[test]
fn optional_resolution_distinguishes_absent_and_incompatible_registered_keys() {
    let mut services = Services::new();
    services.register(local::SERVICE).unwrap();
    let registry = services.freeze();
    assert!(
        registry
            .resolve_optional_singleton_trait::<dyn Read>("absent")
            .unwrap()
            .is_none()
    );
    assert!(matches!(
        registry.resolve_singleton_trait::<dyn Read>("absent"),
        Err(ResolveError::Missing { name: "absent" })
    ));
    assert!(matches!(
        registry.resolve_optional_singleton_trait::<dyn Read + Send + Sync>("reader"),
        Err(ResolveError::TypeMismatch { name: "reader" })
    ));
    assert!(matches!(
        registry.resolve_optional_singleton_trait::<dyn Read>("local"),
        Err(ResolveError::TypeMismatch { name: "local" })
    ));

    // Existing optional owned/shared lookup must see the registered trait key too.
    let alias = coconsole::__internal::ServiceIdentity::<Local>::new("reader");
    for error in [
        registry
            .resolve_optional_singleton::<_, fn() -> Local>(alias)
            .err()
            .unwrap(),
        registry
            .resolve_optional_transient::<_, fn() -> Local>(alias)
            .err()
            .unwrap(),
    ] {
        assert!(matches!(
            error,
            ResolveError::TypeMismatch { name: "reader" }
        ));
    }
}

#[singleton(bind(fail = dyn Read))]
fn broken() -> Result<Local, io::Error> {
    Err(io::Error::new(io::ErrorKind::NotFound, "original failure"))
}

#[test]
fn registered_constructor_failure_remains_an_error_with_its_original_cause() {
    let mut services = Services::new();
    services.register(broken::SERVICE).unwrap();
    match services
        .freeze()
        .resolve_optional_singleton_trait::<dyn Read>("fail")
    {
        Err(ResolveError::Constructor(failure)) => {
            let cause = failure
                .source()
                .unwrap()
                .downcast_ref::<io::Error>()
                .unwrap();
            assert_eq!(cause.kind(), io::ErrorKind::NotFound);
        }
        _ => panic!("a registered failing constructor must not look absent"),
    }
}

struct ThreadSafe;

impl Read for ThreadSafe {
    fn value(&self) -> u8 {
        9
    }
}

#[singleton(bind(thread_reader = dyn Read + Send + Sync))]
fn thread_safe() -> ThreadSafe {
    ThreadSafe
}

#[test]
fn explicit_thread_safe_view_does_not_require_a_thread_safe_registry() {
    let mut services = Services::new();
    services.register(thread_safe::SERVICE).unwrap();
    let value = services
        .freeze()
        .resolve_singleton_trait::<dyn Read + Send + Sync>("thread_reader")
        .unwrap();
    assert_eq!(std::thread::spawn(move || value.value()).join().unwrap(), 9);
}

static ATTEMPTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[singleton(bind(retry_reader = dyn Read))]
fn retry() -> Result<Local, &'static str> {
    if ATTEMPTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 {
        return Err("try again");
    }
    Ok(local())
}

#[test]
fn bindings_stay_lazy_and_retry_through_the_shared_cache() {
    use std::sync::atomic::Ordering;

    let mut services = Services::new();
    services.register(retry::SERVICE).unwrap();
    let registry = services.freeze();
    assert_eq!(ATTEMPTS.load(Ordering::Relaxed), 0);
    assert!(matches!(
        registry.resolve_singleton_trait::<dyn Read>("retry_reader"),
        Err(ResolveError::Constructor(_))
    ));
    let view = registry
        .resolve_singleton_trait::<dyn Read>("retry_reader")
        .unwrap();
    let concrete: Arc<dyn Read> = registry
        .resolve_singleton::<_, fn() -> Result<Local, &'static str>>(retry::SERVICE.identity())
        .unwrap();
    assert!(Arc::ptr_eq(&view, &concrete));
    assert_eq!(ATTEMPTS.load(Ordering::Relaxed), 2);
}
