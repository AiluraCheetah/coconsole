//! Declared dependency cycle diagnostics.

mod common;
use common::required_dep;

use coconsole_container::{
    ConstructorMode, DependencyGraphError, DependencyRequest, ServiceDescriptor, ServiceIdentity,
    ServiceIdentityRef, ServiceLifetime, Services,
};

/// Freeze and validate `services`, returning the reported cycle path.
fn cycle_path(services: Services) -> Vec<&'static str> {
    match services.freeze().validate() {
        Err(DependencyGraphError::Cycle { path }) => path,
        Err(other) => panic!("unexpected: {other:?}"),
        Ok(()) => panic!("expected a dependency cycle, validation passed"),
    }
}

#[test]
fn direct_declared_cycle_is_reported_with_path() {
    struct A;
    struct B;

    const A_ID: ServiceIdentity<A> = ServiceIdentity::new("a");
    const B_ID: ServiceIdentity<B> = ServiceIdentity::new("b");

    const A_DEPS: &[DependencyRequest] = &[required_dep(
        ServiceIdentityRef::new("b"),
        std::any::TypeId::of::<B>(),
    )];

    const B_DEPS: &[DependencyRequest] = &[required_dep(
        ServiceIdentityRef::new("a"),
        std::any::TypeId::of::<A>(),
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
    assert_eq!(cycle_path(services), vec!["a", "b", "a"]);
}

#[test]
fn transitive_declared_cycle_is_reported_with_path() {
    struct A;
    struct B;
    struct C;

    const A_ID: ServiceIdentity<A> = ServiceIdentity::new("a");
    const B_ID: ServiceIdentity<B> = ServiceIdentity::new("b");
    const C_ID: ServiceIdentity<C> = ServiceIdentity::new("c");

    const A_DEPS: &[DependencyRequest] = &[required_dep(
        ServiceIdentityRef::new("b"),
        std::any::TypeId::of::<B>(),
    )];
    const B_DEPS: &[DependencyRequest] = &[required_dep(
        ServiceIdentityRef::new("c"),
        std::any::TypeId::of::<C>(),
    )];
    const C_DEPS: &[DependencyRequest] = &[required_dep(
        ServiceIdentityRef::new("a"),
        std::any::TypeId::of::<A>(),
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
    assert_eq!(cycle_path(services), vec!["a", "b", "c", "a"]);
}

#[test]
fn self_loop_declared_cycle_is_reported() {
    struct A;

    const A_ID: ServiceIdentity<A> = ServiceIdentity::new("a");

    const A_DEPS: &[DependencyRequest] = &[required_dep(
        ServiceIdentityRef::new("a"),
        std::any::TypeId::of::<A>(),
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
    assert_eq!(cycle_path(services), vec!["a", "a"]);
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
    let path = cycle_path(services);
    // alias edge r -> b plus declared edge b -> r closes a cycle
    assert!(path.contains(&"r") && path.contains(&"b"));
}
