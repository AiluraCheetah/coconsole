//! Consolidated resolution diagnostics contract (issue #146 / 04.19).
//!
//! Feature suites pin which variant each failure produces; this suite pins
//! the rendered contract behind those variants: the service and dependency
//! names, dependency paths, and preserved causes a caller can rely on when
//! reporting a registration, graph, or resolution failure.

use std::any::{Any, TypeId};
use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole_container::{
    ConstructorMode, DependencyGraphError, DependencyOwnership, DependencyRequest,
    ErasedConstructorError, ErasedInvokeError, FrozenServices, GeneratedBinding, ResolveError,
    ServiceDescriptor, ServiceIdentity, ServiceIdentityRef, ServiceLifetime,
    ServiceRegistrationError, Services, erase_dependency_error, generated_binding,
};

#[derive(Debug)]
struct A;
#[derive(Debug)]
struct B;
#[derive(Debug)]
struct Local;

#[derive(Debug)]
struct RootCause;

impl core::fmt::Display for RootCause {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("root cause")
    }
}

impl Error for RootCause {}

#[derive(Debug)]
struct OuterError(RootCause);

impl core::fmt::Display for OuterError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("outer failure")
    }
}

impl Error for OuterError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.0)
    }
}

fn chain_messages(error: &(dyn Error + 'static)) -> Vec<String> {
    let mut messages = Vec::new();
    let mut current: Option<&(dyn Error + 'static)> = Some(error);
    while let Some(cause) = current {
        messages.push(format!("{cause}"));
        current = cause.source();
    }
    messages
}

fn build_a() -> A {
    A
}

fn build_outer() -> Result<Local, OuterError> {
    Err(OuterError(RootCause))
}

#[test]
fn missing_dependency_names_service_and_dependency_at_graph_and_runtime() {
    const A_ID: ServiceIdentity<A> = ServiceIdentity::new("a");
    const B_ID: ServiceIdentity<B> = ServiceIdentity::new("b");
    const B_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        ServiceIdentityRef::new("missing"),
        TypeId::of::<A>(),
        DependencyOwnership::Owned,
    )];

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            A_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_a as fn() -> A,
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

    // Static validation attributes the failure to both endpoint names and
    // carries no hidden cause behind the graph error itself.
    let graph_err = registry.validate().unwrap_err();
    assert_eq!(
        graph_err,
        DependencyGraphError::MissingRequired {
            service: "b",
            dependency: "missing",
        }
    );
    assert_eq!(
        format!("{graph_err}"),
        "service 'b' requires missing dependency 'missing'"
    );
    assert!(graph_err.source().is_none());

    // Resolution surfaces the same failure under the graph prefix, still
    // without constructing anything.
    let resolve_err = registry.resolve_transient::<A, fn() -> A>(A_ID);
    assert_eq!(
        format!("{}", resolve_err.unwrap_err()),
        "invalid declared dependency graph: service 'b' requires missing dependency 'missing'"
    );

    // A runtime lookup of an unregistered key reports the key alone.
    let empty = Services::new().freeze();
    let missing = empty.resolve_transient::<A, fn() -> A>(A_ID).unwrap_err();
    assert_eq!(missing, ResolveError::Missing { name: "a" });
    assert_eq!(format!("{missing}"), "service 'a' is not registered");
    assert!(missing.source().is_none());
}

#[test]
fn registration_diagnostics_name_the_rejected_key_and_keep_the_builder_usable() {
    const CACHE_ID: ServiceIdentity<A> = ServiceIdentity::new("cache");

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            CACHE_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_a as fn() -> A,
        ))
        .unwrap();

    let duplicate = services
        .register(ServiceDescriptor::generated(
            CACHE_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_a as fn() -> A,
        ))
        .unwrap_err();
    assert_eq!(
        duplicate,
        ServiceRegistrationError::Duplicate { name: "cache" }
    );
    assert_eq!(duplicate.name(), "cache");
    assert_eq!(
        format!("{duplicate}"),
        "service 'cache' is already registered"
    );
    assert!(duplicate.source().is_none());

    let manual = services
        .register(ServiceDescriptor::new(
            ServiceIdentity::<A>::new("manual"),
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_a as fn() -> A,
        ))
        .unwrap_err();
    assert_eq!(
        manual,
        ServiceRegistrationError::NotGenerated { name: "manual" }
    );
    assert_eq!(format!("{manual}"), "service 'manual' is not generated");

    let ghost = services
        .replace(ServiceDescriptor::generated(
            ServiceIdentity::<A>::new("ghost"),
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_a as fn() -> A,
        ))
        .unwrap_err();
    assert_eq!(ghost, ServiceRegistrationError::Missing { name: "ghost" });
    assert_eq!(format!("{ghost}"), "service 'ghost' is not registered");

    // The builder survives every rejected declaration above.
    let registry = services.freeze();
    assert_eq!(registry.len(), 1);
    assert!(registry.contains("cache"));
}

#[test]
fn replacement_of_a_trait_binding_is_rejected_by_name() {
    fn erase() -> Box<dyn Any + Send + Sync> {
        Box::new(())
    }
    const LOCAL_ID: ServiceIdentity<i32> = ServiceIdentity::new("local");
    const BINDING: GeneratedBinding =
        generated_binding("reader", "local", TypeId::of::<i32>(), erase);
    static BINDINGS: &[GeneratedBinding] = &[BINDING];

    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                LOCAL_ID,
                ServiceLifetime::Singleton,
                ConstructorMode::Sync,
                &[],
                || 7_i32,
            )
            .with_generated_bindings(BINDINGS),
        )
        .unwrap();

    let err = services
        .replace(ServiceDescriptor::generated(
            ServiceIdentity::<i32>::new("reader"),
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            || 7_i32,
        ))
        .unwrap_err();
    assert_eq!(err, ServiceRegistrationError::Binding { name: "reader" });
    assert_eq!(
        format!("{err}"),
        "service 'reader' is a generated trait binding, not a concrete service"
    );

    // The rejected replacement leaves the original registration unchanged.
    let registry = services.freeze();
    assert!(registry.contains("local"));
    assert!(registry.contains("reader"));
}

#[test]
fn incompatible_dependency_diagnostics_attribute_both_sides() {
    #[derive(Debug)]
    struct Other;

    const A_ID: ServiceIdentity<A> = ServiceIdentity::new("a");
    const B_ID: ServiceIdentity<B> = ServiceIdentity::new("b");

    // Registered type identity differs from the declared request.
    const TYPE_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        A_ID.as_ref(),
        TypeId::of::<Other>(),
        DependencyOwnership::Owned,
    )];
    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            A_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_a as fn() -> A,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            B_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            TYPE_DEPS,
            || B,
        ))
        .unwrap();
    let registry = services.freeze();
    let err = registry.validate().unwrap_err();
    assert_eq!(
        err,
        DependencyGraphError::TypeMismatch {
            service: "b",
            dependency: "a",
            expected: TypeId::of::<Other>(),
            found: TypeId::of::<A>(),
        }
    );
    assert_eq!(
        format!("{err}"),
        format!(
            "service 'b' dependency 'a' type mismatch: expected {:?}, found {:?}",
            TypeId::of::<Other>(),
            TypeId::of::<A>()
        )
    );

    // Registered lifetime differs from the declared ownership.
    const OWNERSHIP_DEPS: &[DependencyRequest] = &[DependencyRequest::optional_typed(
        A_ID.as_ref(),
        TypeId::of::<A>(),
        DependencyOwnership::Shared,
    )];
    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            A_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_a as fn() -> A,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            B_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            OWNERSHIP_DEPS,
            || B,
        ))
        .unwrap();
    let registry = services.freeze();
    let err = registry.validate().unwrap_err();
    assert_eq!(
        err,
        DependencyGraphError::OwnershipMismatch {
            service: "b",
            dependency: "a",
            requested: DependencyOwnership::Shared,
            found: ServiceLifetime::Transient,
        }
    );
    assert_eq!(
        format!("{err}"),
        "service 'b' dependency 'a' ownership mismatch: requested Shared, \
         target lifetime Transient"
    );
}

#[test]
fn sync_to_async_chain_renders_the_attributable_path() {
    #[derive(Debug)]
    struct S1;
    #[derive(Debug)]
    struct S2;
    #[derive(Debug)]
    struct AsyncTarget;

    const ROOT_ID: ServiceIdentity<S1> = ServiceIdentity::new("root");
    const S2_ID: ServiceIdentity<S2> = ServiceIdentity::new("s2");
    const ASYNC_ID: ServiceIdentity<AsyncTarget> = ServiceIdentity::new("async_target");

    const ROOT_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        S2_ID.as_ref(),
        TypeId::of::<S2>(),
        DependencyOwnership::Owned,
    )];
    const S2_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        ASYNC_ID.as_ref(),
        TypeId::of::<AsyncTarget>(),
        DependencyOwnership::Owned,
    )];

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            ROOT_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            ROOT_DEPS,
            || S1,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            S2_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            S2_DEPS,
            |_target: AsyncTarget| S2,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            ASYNC_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Async,
            &[],
            || AsyncTarget,
        ))
        .unwrap();
    let registry = services.freeze();

    let err = registry.validate().unwrap_err();
    assert_eq!(
        err,
        DependencyGraphError::SyncAsyncIncompatibility {
            path: vec!["root", "s2", "async_target"],
        }
    );
    assert_eq!(
        format!("{err}"),
        "synchronous dependency chain is incompatible with async: \
         root -> s2 -> async_target"
    );
}

#[test]
fn declared_cycle_renders_the_full_path_through_resolution() {
    #[derive(Debug)]
    struct N1;
    #[derive(Debug)]
    struct N2;
    #[derive(Debug)]
    struct N3;

    const A_ID: ServiceIdentity<N1> = ServiceIdentity::new("a");
    const B_ID: ServiceIdentity<N2> = ServiceIdentity::new("b");
    const C_ID: ServiceIdentity<N3> = ServiceIdentity::new("c");

    const A_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        B_ID.as_ref(),
        TypeId::of::<N2>(),
        DependencyOwnership::Owned,
    )];
    const B_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        C_ID.as_ref(),
        TypeId::of::<N3>(),
        DependencyOwnership::Owned,
    )];
    const C_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
        A_ID.as_ref(),
        TypeId::of::<N1>(),
        DependencyOwnership::Owned,
    )];

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            A_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            A_DEPS,
            || N1,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            B_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            B_DEPS,
            || N2,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            C_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            C_DEPS,
            || N3,
        ))
        .unwrap();
    let registry = services.freeze();

    let err = registry.validate().unwrap_err();
    assert_eq!(
        err,
        DependencyGraphError::Cycle {
            path: vec!["a", "b", "c", "a"],
        }
    );
    assert_eq!(format!("{err}"), "dependency cycle: a -> b -> c -> a");

    let resolve_err = registry.resolve_transient::<N1, fn() -> N1>(A_ID);
    assert_eq!(
        format!("{}", resolve_err.unwrap_err()),
        "invalid declared dependency graph: dependency cycle: a -> b -> c -> a"
    );
}

#[test]
fn resolution_mode_lifetime_and_type_mismatches_name_service_and_found_shape() {
    const T_ID: ServiceIdentity<A> = ServiceIdentity::new("t");
    const ASYNC_ID: ServiceIdentity<A> = ServiceIdentity::new("async_svc");

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            T_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            &[],
            build_a as fn() -> A,
        ))
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            ASYNC_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Async,
            &[],
            build_a as fn() -> A,
        ))
        .unwrap();
    let registry = services.freeze();

    let mode = registry
        .resolve_transient::<A, fn() -> A>(ASYNC_ID)
        .unwrap_err();
    assert_eq!(
        mode,
        ResolveError::ModeMismatch {
            name: "async_svc",
            found: ConstructorMode::Async,
        }
    );
    assert_eq!(
        format!("{mode}"),
        "service 'async_svc' has constructor mode Async, which does not match the requested invocation"
    );
    assert!(mode.source().is_none());

    let lifetime = registry
        .resolve_singleton::<A, fn() -> A>(T_ID)
        .unwrap_err();
    assert_eq!(
        lifetime,
        ResolveError::LifetimeMismatch {
            name: "t",
            found: ServiceLifetime::Transient,
        }
    );
    assert_eq!(
        format!("{lifetime}"),
        "service 't' has lifetime Transient, which does not match the requested resolution"
    );

    #[derive(Debug)]

    struct Other;
    let type_mismatch = registry
        .resolve_transient::<Other, fn() -> Other>(ServiceIdentity::<Other>::new("t"))
        .unwrap_err();
    assert_eq!(type_mismatch, ResolveError::TypeMismatch { name: "t" });
    assert_eq!(
        format!("{type_mismatch}"),
        "service 't' does not match the requested type"
    );
}

fn erase_outer(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    let boxed: Box<dyn Error + Send + Sync> = Box::new(OuterError(RootCause));
    Err(ErasedInvokeError::Constructor(Box::new(boxed)))
}

const OUTER_ID: ServiceIdentity<Local> = ServiceIdentity::new("outer");

#[test]
fn constructor_failure_preserves_the_cause_chain_typed_and_erased() {
    // Typed resolution keeps the concrete error and its own source chain.
    let typed_services = {
        let mut services = Services::new();
        services
            .register(ServiceDescriptor::generated(
                OUTER_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                &[],
                build_outer as fn() -> Result<Local, OuterError>,
            ))
            .unwrap();
        services.freeze()
    };
    let typed = typed_services
        .resolve_transient::<Local, fn() -> Result<Local, OuterError>>(OUTER_ID)
        .unwrap_err();
    assert_eq!(
        chain_messages(&typed),
        [
            "service constructor failed: outer failure",
            "outer failure",
            "root cause",
        ]
    );

    // Erased resolution mirrors the same rendered chain, with the erased
    // carrier repeating the carried message above the preserved source.
    let erased_services = {
        let mut services = Services::new();
        services
            .register(
                ServiceDescriptor::generated(
                    OUTER_ID,
                    ServiceLifetime::Transient,
                    ConstructorMode::Sync,
                    &[],
                    || Local,
                )
                .with_erased_invoker(erase_outer),
            )
            .unwrap();
        services.freeze()
    };
    let erased = erased_services
        .resolve_transient_erased(OUTER_ID)
        .unwrap_err();
    assert!(matches!(erased, ResolveError::Constructor(_)));
    assert_eq!(
        chain_messages(&erased),
        [
            "service constructor failed: outer failure",
            "outer failure",
            "outer failure",
            "root cause",
        ]
    );
}

#[derive(Debug)]
struct DepA;
#[derive(Debug)]
struct DepB;

const DEP_A_ID: ServiceIdentity<DepA> = ServiceIdentity::new("a");
const DEP_B_ID: ServiceIdentity<DepB> = ServiceIdentity::new("b");
const DEP_B_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
    DEP_A_ID.as_ref(),
    TypeId::of::<DepA>(),
    DependencyOwnership::Owned,
)];

fn erase_dep_a(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    let boxed: Box<dyn Error + Send + Sync> = Box::new(OuterError(RootCause));
    Err(ErasedInvokeError::Constructor(Box::new(boxed)))
}

fn erase_dep_b(services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
    match services.resolve_transient_erased::<DepA>(DEP_A_ID) {
        Ok(_a) => Ok(Box::new(DepB)),
        Err(error) => Err(ErasedInvokeError::Dependency(erase_dependency_error(
            "a", error,
        ))),
    }
}

#[test]
fn dependency_failure_names_the_declared_dependency_and_keeps_the_chain() {
    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                DEP_A_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                &[],
                || DepA,
            )
            .with_erased_invoker(erase_dep_a),
        )
        .unwrap();
    services
        .register(
            ServiceDescriptor::generated(
                DEP_B_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                DEP_B_DEPS,
                || DepB,
            )
            .with_erased_invoker(erase_dep_b),
        )
        .unwrap();
    let registry = services.freeze();

    let err = registry.resolve_transient_erased(DEP_B_ID).unwrap_err();
    assert!(matches!(err, ResolveError::Dependency(_)), "{err:?}");

    // Every hop stays attributable: the outer resolution, the erased
    // carrier, the dependency-failure wrapper naming 'a', the dependency's
    // own resolution failure, and finally the preserved constructor cause.
    let attributed = "dependency 'a': service constructor failed: outer failure";
    assert_eq!(
        chain_messages(&err),
        [
            attributed,
            attributed,
            attributed,
            "service constructor failed: outer failure",
            "outer failure",
            "outer failure",
            "root cause",
        ]
    );
}

static CANCEL_ATTEMPTS: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug)]
struct CancelCache;

fn build_cancel_cache() -> Result<CancelCache, &'static str> {
    if CANCEL_ATTEMPTS.fetch_add(1, Ordering::SeqCst) == 0 {
        Err("cancelled")
    } else {
        Ok(CancelCache)
    }
}

#[test]
fn cancellation_diagnostics_are_observable_and_retryable() {
    const CACHE_ID: ServiceIdentity<CancelCache> = ServiceIdentity::new("cache");
    CANCEL_ATTEMPTS.store(0, Ordering::SeqCst);

    let mut services = Services::new();
    services
        .register(ServiceDescriptor::generated(
            CACHE_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_cancel_cache as fn() -> Result<CancelCache, &'static str>,
        ))
        .unwrap();
    let registry = services.freeze();

    // A constructor reporting cooperative cancellation keeps its own error;
    // the failed attempt is released, never cached as a permanent failure.
    let cancelled = registry
        .resolve_singleton::<CancelCache, fn() -> Result<CancelCache, &'static str>>(CACHE_ID)
        .unwrap_err();
    assert_eq!(cancelled, ResolveError::Constructor("cancelled"));
    assert_eq!(
        format!("{cancelled}"),
        "service constructor failed: cancelled"
    );

    let published = registry
        .resolve_singleton::<CancelCache, fn() -> Result<CancelCache, &'static str>>(CACHE_ID)
        .expect("the retry after cancellation publishes");
    let again = registry
        .resolve_singleton::<CancelCache, fn() -> Result<CancelCache, &'static str>>(CACHE_ID)
        .expect("the published instance is shared");
    assert!(Arc::ptr_eq(&published, &again));
    assert_eq!(CANCEL_ATTEMPTS.load(Ordering::SeqCst), 2);

    // The waiter-cancellation variant is staged for the async execution
    // boundary: no synchronous trigger produces it yet, so its rendered
    // contract is pinned here for that plumbing to inherit unchanged.
    let waiter: ResolveError<ErasedConstructorError> = ResolveError::Cancelled { name: "cache" };
    assert_eq!(
        format!("{waiter}"),
        "service 'cache' resolution was cancelled while waiting for initialization"
    );
    assert!(waiter.source().is_none());
}
