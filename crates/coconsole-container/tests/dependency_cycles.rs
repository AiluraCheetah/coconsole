//! Declared dependency cycle diagnostics (issue #139 / 04.12).

use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole_container::{
    ConstructorMode, DependencyGraphError, DependencyRequest, ServiceDescriptor, ServiceIdentity,
    ServiceIdentityRef, ServiceLifetime, Services,
};

#[test]
fn direct_declared_cycle_is_reported_with_path() {
    struct A;
    struct B;

    const A_ID: ServiceIdentity<A> = ServiceIdentity::new("a");
    const B_ID: ServiceIdentity<B> = ServiceIdentity::new("b");

    const A_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        ServiceIdentityRef::new("b"),
        std::any::TypeId::of::<B>(),
        coconsole_container::DependencyOwnership::Owned,
    )];

    const B_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        ServiceIdentityRef::new("a"),
        std::any::TypeId::of::<A>(),
        coconsole_container::DependencyOwnership::Owned,
    )];

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            A_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            A_DEPS,
            || A,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            B_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            B_DEPS,
            || B,
        ))
        .unwrap();
    let registry = services.freeze();
    let err = registry.validate().unwrap_err();
    match err {
        DependencyGraphError::Cycle { path } => {
            // direct cycle a -> b (and back to a)
            assert_eq!(path, vec!["a", "b", "a"]);
        }
        other => panic!("unexpected: {other:?}"),
    }
}

#[test]
fn transitive_declared_cycle_is_reported_with_path() {
    struct A;
    struct B;
    struct C;

    const A_ID: ServiceIdentity<A> = ServiceIdentity::new("a");
    const B_ID: ServiceIdentity<B> = ServiceIdentity::new("b");
    const C_ID: ServiceIdentity<C> = ServiceIdentity::new("c");

    const A_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        ServiceIdentityRef::new("b"),
        std::any::TypeId::of::<B>(),
        coconsole_container::DependencyOwnership::Owned,
    )];
    const B_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        ServiceIdentityRef::new("c"),
        std::any::TypeId::of::<C>(),
        coconsole_container::DependencyOwnership::Owned,
    )];
    const C_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        ServiceIdentityRef::new("a"),
        std::any::TypeId::of::<A>(),
        coconsole_container::DependencyOwnership::Owned,
    )];

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            A_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            A_DEPS,
            || A,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            B_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            B_DEPS,
            || B,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            C_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            C_DEPS,
            || C,
        ))
        .unwrap();
    let registry = services.freeze();
    let err = registry.validate().unwrap_err();
    match err {
        DependencyGraphError::Cycle { path } => {
            assert_eq!(path, vec!["a", "b", "c", "a"]);
        }
        other => panic!("unexpected: {other:?}"),
    }
    let _ = (AtomicUsize::new(0), Ordering::SeqCst);
}

#[test]
fn acyclic_graph_validates() {
    struct A;
    struct B;
    const A_ID: ServiceIdentity<A> = ServiceIdentity::new("a");
    const B_ID: ServiceIdentity<B> = ServiceIdentity::new("b");
    const B_DEPS: &[DependencyRequest] =
        &[DependencyRequest::required(ServiceIdentityRef::new("a"))];
    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            A_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            || A,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            B_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            B_DEPS,
            || B,
        ))
        .unwrap();
    let registry = services.freeze();
    registry.validate().unwrap();
}

#[test]
fn self_loop_declared_cycle_is_reported() {
    struct A;

    const A_ID: ServiceIdentity<A> = ServiceIdentity::new("a");

    const A_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        ServiceIdentityRef::new("a"),
        std::any::TypeId::of::<A>(),
        coconsole_container::DependencyOwnership::Owned,
    )];

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            A_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            A_DEPS,
            || A,
        ))
        .unwrap();
    let registry = services.freeze();
    let err = registry.validate().unwrap_err();
    match err {
        DependencyGraphError::Cycle { path } => {
            assert_eq!(path, vec!["a", "a"]);
        }
        other => panic!("unexpected: {other:?}"),
    }
}
#[test]
fn alias_cycle_is_reported() {
    struct A;
    struct B;

    const A_ID: ServiceIdentity<A> = ServiceIdentity::new("a");
    const B_ID: ServiceIdentity<B> = ServiceIdentity::new("b");

    fn erase() -> Box<dyn std::any::Any + Send + Sync> {
        Box::new(())
    }
    const BINDING: coconsole_container::GeneratedBinding =
        coconsole_container::generated_binding("r", "b", std::any::TypeId::of::<B>(), erase);
    static BINDINGS: &[coconsole_container::GeneratedBinding] = &[BINDING];

    const B_DEPS: &[DependencyRequest] =
        &[DependencyRequest::required(ServiceIdentityRef::new("r"))];

    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                A_ID,
                ServiceLifetime::Singleton,
                ConstructorMode::Sync,
                &[],
                || A,
            )
            .with_generated_bindings(BINDINGS),
        )
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            B_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            B_DEPS,
            || B,
        ))
        .unwrap();
    let registry = services.freeze();
    let err = registry.validate().unwrap_err();
    match err {
        DependencyGraphError::Cycle { path } => {
            // alias edge r -> b plus declared edge b -> r closes a cycle
            assert!(path.contains(&"r") && path.contains(&"b"));
        }
        other => panic!("unexpected: {other:?}"),
    }
}
