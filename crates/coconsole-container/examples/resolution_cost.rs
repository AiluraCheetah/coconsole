//! Comparable DI resolution cost measurements.
//!
//! Run with `cargo run --release -p coconsole-container --example resolution_cost`.
//! Each scenario reports mean nanoseconds per operation over a looped run in
//! the same process, so the paths are comparable to each other on one host.
//! The numbers are a local regression signal, not a cross-machine
//! benchmark claim.

use std::any::TypeId;
use std::convert::Infallible;
use std::hint::black_box;
use std::time::Instant;

use coconsole_container::{
    ConstructorMode, DependencyOwnership, DependencyRequest, ErasedInvokeError, FrozenServices,
    ResolveError, ServiceDescriptor, ServiceIdentity, ServiceIdentityRef, ServiceLifetime,
    Services, TypedInvokeError, TypedServiceInvoker, erase_dependency_error,
};

struct Root;
struct Leaf {
    _root: Root,
}
struct Node;

fn build_root() -> Root {
    Root
}

fn erase_root(_services: &FrozenServices) -> Result<Box<dyn std::any::Any>, ErasedInvokeError> {
    Ok(Box::new(Root))
}

const ROOT_ID: ServiceIdentity<Root> = ServiceIdentity::new("root");
const LEAF_ID: ServiceIdentity<Leaf> = ServiceIdentity::new("leaf");
const LEAF_DEPS: &[DependencyRequest] = &[DependencyRequest::required_typed(
    ROOT_ID.as_ref(),
    TypeId::of::<Root>(),
    DependencyOwnership::Owned,
)];

fn build_leaf(services: &FrozenServices) -> Result<Leaf, TypedInvokeError<Infallible>> {
    services
        .resolve_transient_erased::<Root>(ROOT_ID)
        .map(|root| Leaf { _root: root })
        .map_err(|error| TypedInvokeError::Dependency("root", error))
}

fn erase_leaf(services: &FrozenServices) -> Result<Box<dyn std::any::Any>, ErasedInvokeError> {
    match services.resolve_transient_erased::<Root>(ROOT_ID) {
        Ok(root) => Ok(Box::new(Leaf { _root: root })),
        Err(error) => Err(ErasedInvokeError::Dependency(erase_dependency_error(
            "root", error,
        ))),
    }
}

fn measure(label: &str, iterations: u32, mut run: impl FnMut()) {
    run();
    let start = Instant::now();
    for _ in 0..iterations {
        run();
    }
    let elapsed = start.elapsed();
    println!(
        "{label}: {} ns/op over {iterations} iterations",
        elapsed.as_nanos() / u128::from(iterations)
    );
}

fn chain_registry(nodes: usize) -> FrozenServices {
    let mut services = Services::new();
    let mut previous: Option<ServiceIdentityRef> = None;
    for index in 0..nodes {
        let name: &'static str = Box::leak(format!("node_{index}").into_boxed_str());
        let identity = ServiceIdentity::<Node>::new(name);
        let deps: &'static [DependencyRequest] = match previous {
            Some(previous) => Box::leak(
                vec![DependencyRequest::required_typed(
                    previous,
                    TypeId::of::<Node>(),
                    DependencyOwnership::Owned,
                )]
                .into_boxed_slice(),
            ),
            None => &[],
        };
        services
            .register(ServiceDescriptor::generated(
                identity,
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                deps,
                || Node,
            ))
            .expect("chain descriptors register");
        previous = Some(identity.as_ref());
    }
    services.freeze()
}

fn main() {
    // Registration + freeze + first (uncached) validation of a declared
    // 128-node chain. Names are leaked per iteration; this is a short-lived
    // measurement process.
    measure("register_freeze_validate_chain_128", 200, || {
        let registry = chain_registry(128);
        let _ = black_box(registry.validate());
    });

    // Repeated sync-handler validation against one frozen chain: the
    // projected graph and its index are reused across calls, so only
    // the walk itself is measured.
    let chain = chain_registry(128);
    assert!(
        chain
            .validate_sync_handler("handler", &["node_127"])
            .is_ok()
    );
    measure("validate_sync_handler_repeated_chain_128", 20_000, || {
        let validation = black_box(chain.validate_sync_handler("handler", &["node_127"]));
        validation.expect("chain is all sync");
    });

    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                ROOT_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                &[],
                build_root as fn() -> Root,
            )
            .with_erased_invoker(erase_root),
        )
        .expect("root registers");
    services
        .register(ServiceDescriptor::generated(
            LEAF_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            LEAF_DEPS,
            TypedServiceInvoker::<Leaf, Infallible>(build_leaf),
        ))
        .expect("leaf registers");
    let registry = services.freeze();

    measure("resolve_transient_typed_no_deps", 20_000, || {
        black_box(
            registry
                .resolve_transient::<Root, fn() -> Root>(ROOT_ID)
                .expect("root resolves"),
        );
    });
    measure("resolve_transient_erased_no_deps", 20_000, || {
        black_box(
            registry
                .resolve_transient_erased::<Root>(ROOT_ID)
                .expect("root resolves erased"),
        );
    });
    measure("resolve_dependent_typed", 20_000, || {
        black_box(
            registry
                .resolve_transient::<Leaf, TypedServiceInvoker<Leaf, Infallible>>(LEAF_ID)
                .expect("leaf resolves"),
        );
    });

    // Erased dependent path needs an erased invoker on the leaf descriptor,
    // so it runs against its own registry.
    let mut erased_services = Services::new();
    erased_services
        .register(
            ServiceDescriptor::generated(
                ROOT_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                &[],
                build_root as fn() -> Root,
            )
            .with_erased_invoker(erase_root),
        )
        .expect("root registers");
    erased_services
        .register(
            ServiceDescriptor::generated(
                LEAF_ID,
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                LEAF_DEPS,
                || Leaf { _root: Root },
            )
            .with_erased_invoker(erase_leaf),
        )
        .expect("leaf registers");
    let erased_registry = erased_services.freeze();
    measure("resolve_dependent_erased", 20_000, || {
        black_box(
            erased_registry
                .resolve_transient_erased::<Leaf>(LEAF_ID)
                .expect("leaf resolves erased"),
        );
    });

    // Singleton first construction (fresh registry per iteration, so the
    // figure includes freeze of a one-entry registry plus validation) and
    // the cached-hit path on a warm registry.
    measure("resolve_singleton_first_with_freeze", 20_000, || {
        let mut one = Services::new();
        one.register(ServiceDescriptor::generated(
            ROOT_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_root as fn() -> Root,
        ))
        .expect("singleton registers");
        let single = one.freeze();
        black_box(
            single
                .resolve_singleton::<Root, fn() -> Root>(ROOT_ID)
                .expect("singleton resolves"),
        );
    });

    let mut warm_services = Services::new();
    warm_services
        .register(ServiceDescriptor::generated(
            ROOT_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            &[],
            build_root as fn() -> Root,
        ))
        .expect("singleton registers");
    let warm = warm_services.freeze();
    black_box(
        warm.resolve_singleton::<Root, fn() -> Root>(ROOT_ID)
            .expect("singleton warms"),
    );
    measure("resolve_singleton_cached_hit", 20_000, || {
        black_box(
            warm.resolve_singleton::<Root, fn() -> Root>(ROOT_ID)
                .expect("singleton resolves"),
        );
    });

    let empty = Services::new().freeze();
    measure("resolve_missing_failure", 20_000, || {
        let failure = empty.resolve_transient::<Root, fn() -> Root>(ROOT_ID);
        assert!(matches!(failure, Err(ResolveError::Missing { .. })));
        let _ = black_box(failure);
    });
}
