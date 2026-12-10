//! Public declaration and resolution of singleton trait bindings.

use std::{error::Error, io, sync::Arc};

use coconsole::{ResolveError, ServiceRegistrationError, Services, service, singleton};

trait Read {
    fn value(&self) -> u8;
}

struct Local(Arc<u8>);

impl Read for Local {
    fn value(&self) -> u8 {
        *self.0
    }
}

#[singleton(bind(reader = dyn Read))]
fn local() -> Local {
    Local(Arc::new(7))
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

/// Replacement declaration for `local` under the same identity name.
mod bound_replacement {
    use std::sync::Arc;

    use crate::Local;
    use coconsole::singleton;

    #[singleton(bind(reader = dyn super::Read))]
    pub fn local() -> Local {
        Local(Arc::new(9))
    }
}

/// Replacement declaration for `local` without the trait view.
mod unbound_replacement {
    use std::sync::Arc;

    use crate::Local;
    use coconsole::singleton;

    #[singleton]
    pub fn local() -> Local {
        Local(Arc::new(11))
    }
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
fn replacing_a_bound_singleton_replaces_concrete_and_trait_view_together() {
    let mut services = Services::new();
    services.register(local::SERVICE).unwrap();
    services.replace(bound_replacement::local::SERVICE).unwrap();

    let registry = services.freeze();
    assert_eq!(registry.len(), 2);
    let view = registry
        .resolve_singleton_trait::<dyn Read>("reader")
        .unwrap();
    assert_eq!(view.value(), 9, "the trait view sees the replacement");
    let concrete: Arc<dyn Read> = registry
        .resolve_singleton::<_, fn() -> Local>(local::SERVICE.identity())
        .unwrap();
    assert_eq!(
        concrete.value(),
        9,
        "the concrete key resolves only the replacement"
    );
    assert!(Arc::ptr_eq(&concrete, &view));
}

#[test]
fn replacement_without_bindings_removes_the_stale_trait_view() {
    let mut services = Services::new();
    services.register(local::SERVICE).unwrap();
    services
        .replace(unbound_replacement::local::SERVICE)
        .unwrap();

    let registry = services.freeze();
    assert_eq!(registry.len(), 1);
    assert!(!registry.contains("reader"));
    assert_eq!(
        registry
            .resolve_singleton::<_, fn() -> Local>(local::SERVICE.identity())
            .unwrap()
            .0
            .as_ref(),
        &11
    );
    assert!(matches!(
        registry.resolve_singleton_trait::<dyn Read>("reader"),
        Err(ResolveError::Missing { name: "reader" })
    ));
}

#[test]
fn replacing_through_a_binding_key_is_rejected_and_the_view_survives() {
    let mut services = Services::new();
    services.register(local::SERVICE).unwrap();

    assert_eq!(
        services.replace(reader::SERVICE),
        Err(ServiceRegistrationError::Binding { name: "reader" }),
        "a binding key names a view, not a concrete service"
    );

    let registry = services.freeze();
    assert_eq!(registry.len(), 2);
    let view = registry
        .resolve_singleton_trait::<dyn Read>("reader")
        .unwrap();
    assert_eq!(view.value(), 7, "the original declaration is untouched");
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

static AFTER_READER_BUILDS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[derive(Debug)]
struct AfterReader;

#[singleton(bind(failing_reader_view = dyn Read))]
fn failing_reader() -> Result<Local, io::Error> {
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "trait leaf failure",
    ))
}

#[service]
fn after_reader(failing_reader_view: Arc<dyn Read>) -> AfterReader {
    AFTER_READER_BUILDS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let _ = failing_reader_view.value();
    AfterReader
}

/// Finds `T` anywhere in an error's source chain.
fn find_in_chain<'a, T: Error + 'static>(error: &'a (dyn Error + 'static)) -> Option<&'a T> {
    let mut current: Option<&(dyn Error + 'static)> = Some(error);
    while let Some(cause) = current {
        if let Some(found) = cause.downcast_ref::<T>() {
            return Some(found);
        }
        current = cause.source();
    }
    None
}

/// An error that is neither `Send` nor `Sync`, retained through `Rc`.
#[derive(Debug)]
struct RcError(std::rc::Rc<str>);

impl std::fmt::Display for RcError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("nonsync trait boom")
    }
}

impl Error for RcError {}

#[singleton(bind(nonsync_view = dyn Read))]
fn nonsync_reader() -> Result<Local, RcError> {
    Err(RcError(std::rc::Rc::from("held")))
}

#[test]
fn nonsync_trait_error_still_compiles_and_keeps_its_source() {
    // Regression pin for the erased/command Send+Sync capture: trait
    // bindings accept non-`Send + Sync` errors exactly as before; only
    // the erased/command boundary falls back to the message for them.
    let mut services = Services::new();
    services.register(nonsync_reader::SERVICE).unwrap();
    let registry = services.freeze();

    let failure = registry
        .resolve_singleton_trait::<dyn Read>("nonsync_view")
        .err()
        .unwrap();
    assert!(
        format!("{failure}").contains("nonsync trait boom"),
        "{failure}"
    );
    let ResolveError::Constructor(failure) = &failure else {
        panic!("nonsync trait failure must be a constructor failure");
    };
    let source = failure.source().expect("trait failure keeps its source");
    let cause = source
        .downcast_ref::<RcError>()
        .expect("the original nonsync error remains the trait failure's source");
    assert_eq!(&*cause.0, "held");
}

#[test]
fn dependent_trait_failure_keeps_its_source_on_typed_and_erased_paths() {
    AFTER_READER_BUILDS.store(0, std::sync::atomic::Ordering::SeqCst);
    let mut services = Services::new();
    services.register(failing_reader::SERVICE).unwrap();
    services.register(after_reader::SERVICE).unwrap();
    let registry = services.freeze();

    let typed =
        registry
            .resolve_transient::<AfterReader, coconsole::__internal::TypedServiceInvoker<
                AfterReader,
                std::convert::Infallible,
            >>(after_reader::SERVICE.identity());
    assert!(
        matches!(
            &typed,
            Err(ResolveError::Dependency(
                coconsole::TypedInvokeError::Dependency("failing_reader_view", _)
            ))
        ),
        "typed resolution must propagate the trait dependency failure, got {typed:?}"
    );
    let typed_message = format!("{}", typed.as_ref().unwrap_err());
    assert!(
        typed_message.contains("dependency 'failing_reader_view'")
            && typed_message.contains("trait leaf failure"),
        "typed message must attribute the trait dependency, got {typed_message}"
    );
    let cause = find_in_chain::<io::Error>(typed.as_ref().unwrap_err())
        .expect("typed trait failure must retain the original io error");
    assert_eq!(cause.kind(), io::ErrorKind::NotFound);

    let erased = registry.resolve_transient_erased(after_reader::SERVICE.identity());
    assert!(
        matches!(erased, Err(ResolveError::Dependency(_))),
        "erased resolution must propagate the trait dependency failure, got {erased:?}"
    );
    let erased = erased.unwrap_err();
    assert_eq!(
        format!("{erased}"),
        typed_message,
        "typed and erased trait dependency failures render identically"
    );
    let cause = find_in_chain::<io::Error>(&erased)
        .expect("erased trait failure must retain the original io error");
    assert_eq!(cause.kind(), io::ErrorKind::NotFound);
    assert_eq!(
        AFTER_READER_BUILDS.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "the dependent constructor must not run after the trait dependency fails"
    );
}
