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

/// Registers one transient sync node whose constructor records no effects:
/// graph validation is what these scenarios exercise.
fn node<T: 'static>(
    services: &mut Services,
    identity: ServiceIdentity<T>,
    deps: &'static [DependencyRequest],
    build: fn() -> T,
) {
    services
        .register(ServiceDescriptor::generated(
            identity,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            deps,
            build,
        ))
        .unwrap();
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
    node(&mut services, A_ID, A_DEPS, || A);
    node(&mut services, B_ID, B_DEPS, || B);
    assert_eq!(cycle_path(services), vec!["a", "b", "a"]);
}

#[test]
fn transitive_declared_cycle_is_reported_with_path() {
    #[derive(Debug)]
    struct A;
    #[derive(Debug)]
    struct B;
    #[derive(Debug)]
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
    node(&mut services, A_ID, A_DEPS, || A);
    node(&mut services, B_ID, B_DEPS, || B);
    node(&mut services, C_ID, C_DEPS, || C);
    let registry = services.freeze();
    let err = registry.validate().unwrap_err();
    assert_eq!(format!("{err}"), "dependency cycle: a -> b -> c -> a");
    let resolve_err = registry
        .resolve_transient::<A, fn() -> A>(A_ID)
        .unwrap_err();
    assert_eq!(
        format!("{resolve_err}"),
        "invalid declared dependency graph: dependency cycle: a -> b -> c -> a"
    );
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
    node(&mut services, A_ID, A_DEPS, || A);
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
