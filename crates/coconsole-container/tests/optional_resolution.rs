//! Both optional ownership modes distinguish absent keys from registered errors.

use std::{convert::Infallible, error::Error, rc::Rc, sync::Arc};

use coconsole_container::{
    ConstructorMode, ResolveError, ServiceDescriptor, ServiceIdentity, ServiceLifetime, Services,
};

#[derive(Debug)]
struct Local(Rc<()>);

type Build = fn() -> Local;
type Missing = ResolveError<Infallible>;
type BrokenBuild = fn() -> Result<Local, Missing>;

fn build() -> Local {
    Local(Rc::new(()))
}

fn broken() -> Result<Local, Missing> {
    Err(ResolveError::Missing { name: "nested" })
}

const ABSENT: ServiceIdentity<Local> = ServiceIdentity::new("absent");
const OWNED: ServiceIdentity<Local> = ServiceIdentity::new("owned");
const SHARED: ServiceIdentity<Local> = ServiceIdentity::new("shared");

#[test]
fn only_absence_returns_none_and_required_resolution_still_errors() {
    let registry = Services::new().freeze();

    assert!(
        registry
            .resolve_optional_transient::<_, Build>(ABSENT)
            .unwrap()
            .is_none()
    );
    assert!(
        registry
            .resolve_optional_singleton::<_, Build>(ABSENT)
            .unwrap()
            .is_none()
    );
    let missing = ResolveError::Missing { name: "absent" };
    assert_eq!(
        registry.resolve_transient::<_, Build>(ABSENT).unwrap_err(),
        missing
    );
    assert_eq!(
        registry.resolve_singleton::<_, Build>(ABSENT).unwrap_err(),
        missing
    );
}

#[test]
fn present_values_follow_existing_ownership_and_cache_rules() {
    let mut services = Services::new();
    for (identity, lifetime) in [
        (OWNED, ServiceLifetime::Transient),
        (SHARED, ServiceLifetime::Singleton),
    ] {
        services
            .register(ServiceDescriptor::generated(
                identity,
                lifetime,
                ConstructorMode::Sync,
                &[],
                build as Build,
            ))
            .unwrap();
    }
    let registry = services.freeze();
    let first = registry
        .resolve_optional_transient::<_, Build>(OWNED)
        .unwrap()
        .unwrap();
    let second = registry
        .resolve_optional_transient::<_, Build>(OWNED)
        .unwrap()
        .unwrap();
    assert!(!Rc::ptr_eq(&first.0, &second.0));

    let optional = registry
        .resolve_optional_singleton::<_, Build>(SHARED)
        .unwrap()
        .unwrap();
    let required = registry.resolve_singleton::<_, Build>(SHARED).unwrap();
    assert!(Arc::ptr_eq(&optional, &required));
}

#[test]
fn a_missing_dependency_reported_by_a_registered_constructor_is_still_an_error() {
    let mut services = Services::new();
    for (identity, lifetime) in [
        (OWNED, ServiceLifetime::Transient),
        (SHARED, ServiceLifetime::Singleton),
    ] {
        services
            .register(ServiceDescriptor::generated(
                identity,
                lifetime,
                ConstructorMode::Sync,
                &[],
                broken as BrokenBuild,
            ))
            .unwrap();
    }
    let registry = services.freeze();

    for error in [
        registry
            .resolve_optional_transient::<_, BrokenBuild>(OWNED)
            .unwrap_err(),
        registry
            .resolve_optional_singleton::<_, BrokenBuild>(SHARED)
            .unwrap_err(),
    ] {
        let nested = ResolveError::Missing { name: "nested" };
        assert_eq!(error, ResolveError::Constructor(nested.clone()));
        assert_eq!(
            error
                .source()
                .and_then(|cause| cause.downcast_ref::<Missing>()),
            Some(&nested)
        );
    }
}

fn must_not_run() -> Local {
    panic!("invalid requests must fail before calling the constructor")
}

#[test]
fn registered_incompatible_requests_are_not_absence() {
    let mut services = Services::new();
    let async_owned = ServiceIdentity::<Local>::new("async-owned");
    let async_shared = ServiceIdentity::<Local>::new("async-shared");
    for (identity, lifetime, mode) in [
        (OWNED, ServiceLifetime::Transient, ConstructorMode::Sync),
        (SHARED, ServiceLifetime::Singleton, ConstructorMode::Sync),
        (
            async_owned,
            ServiceLifetime::Transient,
            ConstructorMode::Async,
        ),
        (
            async_shared,
            ServiceLifetime::Singleton,
            ConstructorMode::Async,
        ),
    ] {
        // Technical descriptor fixture: verify the requested mode gate independently.
        services
            .register(ServiceDescriptor::generated(
                identity,
                lifetime,
                mode,
                &[],
                must_not_run as Build,
            ))
            .unwrap();
    }
    let registry = services.freeze();

    assert_eq!(
        registry
            .resolve_optional_transient::<_, Build>(SHARED)
            .unwrap_err(),
        ResolveError::LifetimeMismatch {
            name: "shared",
            found: ServiceLifetime::Singleton
        }
    );
    assert_eq!(
        registry
            .resolve_optional_singleton::<_, Build>(OWNED)
            .unwrap_err(),
        ResolveError::LifetimeMismatch {
            name: "owned",
            found: ServiceLifetime::Transient
        }
    );
    assert_eq!(
        registry
            .resolve_optional_transient::<_, Build>(async_owned)
            .unwrap_err(),
        ResolveError::ModeMismatch {
            name: "async-owned",
            found: ConstructorMode::Async
        }
    );
    assert_eq!(
        registry
            .resolve_optional_singleton::<_, Build>(async_shared)
            .unwrap_err(),
        ResolveError::ModeMismatch {
            name: "async-shared",
            found: ConstructorMode::Async
        }
    );
    assert_eq!(
        registry
            .resolve_optional_transient::<_, fn() -> String>(ServiceIdentity::new("owned"))
            .unwrap_err(),
        ResolveError::TypeMismatch { name: "owned" }
    );
    assert_eq!(
        registry
            .resolve_optional_singleton::<_, fn() -> String>(ServiceIdentity::new("shared"))
            .unwrap_err(),
        ResolveError::TypeMismatch { name: "shared" }
    );
}
