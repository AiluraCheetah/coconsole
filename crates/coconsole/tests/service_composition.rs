use coconsole::__internal::{ConstructorMode, ServiceDescriptor, ServiceIdentity, ServiceLifetime};
use coconsole::{ServiceRegistrationError, Services};
use std::{
    error::Error,
    sync::atomic::{AtomicUsize, Ordering},
};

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

static CONSTRUCTIONS: AtomicUsize = AtomicUsize::new(0);

mod declarations {
    use super::{CONSTRUCTIONS, Ordering};
    use coconsole::{service, singleton};

    pub struct Cache;
    pub struct Store;
    pub struct Unregistered;

    #[service]
    pub fn transient_cache() -> Cache {
        CONSTRUCTIONS.fetch_add(1, Ordering::SeqCst);
        Cache
    }

    #[singleton]
    pub fn singleton_store() -> Store {
        CONSTRUCTIONS.fetch_add(1, Ordering::SeqCst);
        Store
    }

    #[service]
    pub fn unregistered() -> Unregistered {
        CONSTRUCTIONS.fetch_add(1, Ordering::SeqCst);
        Unregistered
    }

    #[service]
    pub fn counter_free_cache() -> Cache {
        Cache
    }

    pub struct UnitConfig(pub u32);

    #[service]
    pub fn unit_config() -> Result<UnitConfig, ()> {
        Ok(UnitConfig(5))
    }
}

#[test]
fn registers_only_generated_declarations_without_constructing_services() {
    CONSTRUCTIONS.store(0, Ordering::SeqCst);
    let mut services = Services::new();
    services
        .register(declarations::transient_cache::SERVICE)
        .unwrap();
    services
        .register(declarations::singleton_store::SERVICE)
        .unwrap();

    assert_eq!(services.len(), 2);
    assert!(services.contains("transient_cache"));
    assert!(services.contains("singleton_store"));
    let unregistered_name = declarations::unregistered::SERVICE.identity().name();
    assert!(!services.contains(unregistered_name));
    assert_eq!(CONSTRUCTIONS.load(Ordering::SeqCst), 0);
}

#[test]
fn handwritten_descriptors_cannot_be_registered() {
    fn constructor() -> Handwritten {
        Handwritten
    }
    struct Handwritten;

    let descriptor = ServiceDescriptor::new(
        ServiceIdentity::<Handwritten>::new("handwritten"),
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        &[],
        constructor as fn() -> Handwritten,
    );
    let mut services = Services::new();

    assert_eq!(
        services.register(descriptor),
        Err(ServiceRegistrationError::NotGenerated {
            name: "handwritten"
        })
    );
    assert!(services.is_empty());
}

#[test]
fn duplicate_generated_declarations_are_rejected() {
    let mut services = Services::new();
    services
        .register(declarations::transient_cache::SERVICE)
        .unwrap();
    assert!(
        services
            .register(declarations::transient_cache::SERVICE)
            .is_err()
    );
    assert_eq!(services.len(), 1);
    assert_eq!(CONSTRUCTIONS.load(Ordering::SeqCst), 0);
}

#[test]
fn freeze_preserves_generated_descriptors_without_constructing_services() {
    CONSTRUCTIONS.store(0, Ordering::SeqCst);
    let mut services = Services::new();
    services
        .register(declarations::transient_cache::SERVICE)
        .unwrap();
    services
        .register(declarations::singleton_store::SERVICE)
        .unwrap();

    let registry = services.freeze();

    assert_eq!(registry.len(), 2);
    assert!(registry.contains("transient_cache"));
    assert!(registry.contains("singleton_store"));
    assert_eq!(
        registry.descriptor(declarations::transient_cache::SERVICE.identity()),
        Some(&declarations::transient_cache::SERVICE)
    );
    assert_eq!(
        registry.descriptor(declarations::singleton_store::SERVICE.identity()),
        Some(&declarations::singleton_store::SERVICE)
    );
    assert_eq!(CONSTRUCTIONS.load(Ordering::SeqCst), 0);
}

#[test]
fn resolves_fallible_generated_transient_and_propagates_constructor_error() {
    mod fallible {
        use coconsole::service;

        #[derive(Debug)]
        pub struct Thing {
            pub id: u32,
        }

        #[derive(Debug, PartialEq, Eq)]
        pub struct BuildError(pub &'static str);

        impl core::fmt::Display for BuildError {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.write_str(self.0)
            }
        }

        impl std::error::Error for BuildError {}

        #[service]
        pub fn ok_thing() -> Result<Thing, BuildError> {
            Ok(Thing { id: 7 })
        }

        #[service]
        pub fn broken_thing() -> Result<Thing, BuildError> {
            Err(BuildError("boom"))
        }
    }

    let mut services = Services::new();
    services.register(fallible::ok_thing::SERVICE).unwrap();
    services.register(fallible::broken_thing::SERVICE).unwrap();
    let registry = services.freeze();

    let ok = registry
        .resolve_transient::<
            fallible::Thing,
            fn() -> Result<fallible::Thing, fallible::BuildError>,
        >(fallible::ok_thing::SERVICE.identity())
        .expect("ok_thing resolves");
    assert_eq!(ok.id, 7);

    let Err(err) = registry.resolve_transient::<
        fallible::Thing,
        fn() -> Result<fallible::Thing, fallible::BuildError>,
    >(fallible::broken_thing::SERVICE.identity()) else {
        panic!("broken_thing must fail");
    };
    assert!(matches!(
        err,
        coconsole::ResolveError::Constructor(fallible::BuildError("boom"))
    ));
}

#[test]
fn resolves_infallible_generated_transient() {
    let mut services = Services::new();
    services
        .register(declarations::counter_free_cache::SERVICE)
        .unwrap();
    let registry = services.freeze();

    let _cache = registry
        .resolve_transient::<declarations::Cache, fn() -> declarations::Cache>(
            declarations::counter_free_cache::SERVICE.identity(),
        )
        .expect("counter_free_cache resolves");
}

#[test]
fn resolves_typed_service_whose_error_type_has_no_display() {
    // A declaration whose error type implements neither Display nor Error
    // still compiles and resolves through the typed API untouched.
    let mut services = Services::new();
    services
        .register(declarations::unit_config::SERVICE)
        .unwrap();
    let registry = services.freeze();

    let config = registry
        .resolve_transient::<
            declarations::UnitConfig,
            fn() -> Result<declarations::UnitConfig, ()>,
        >(declarations::unit_config::SERVICE.identity())
        .expect("unit_config resolves typed");
    assert_eq!(config.0, 5);

    let erased = registry
        .resolve_transient_erased(declarations::unit_config::SERVICE.identity())
        .expect("unit_config resolves erased");
    assert_eq!(erased.0, 5);
}

mod transitive_failure {
    use super::{AtomicUsize, Ordering};
    use coconsole::service;

    pub static LEAF_BUILDS: AtomicUsize = AtomicUsize::new(0);
    pub static MIDDLE_BUILDS: AtomicUsize = AtomicUsize::new(0);
    pub static TOP_BUILDS: AtomicUsize = AtomicUsize::new(0);

    #[derive(Debug, PartialEq, Eq)]
    pub struct BuildError(pub &'static str);

    impl core::fmt::Display for BuildError {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            f.write_str(self.0)
        }
    }

    impl std::error::Error for BuildError {}

    #[derive(Debug)]
    pub struct Leaf;
    #[derive(Debug)]
    pub struct Middle;
    #[derive(Debug)]
    pub struct Top;

    #[service]
    pub fn broken_leaf() -> Result<Leaf, BuildError> {
        LEAF_BUILDS.fetch_add(1, Ordering::SeqCst);
        Err(BuildError("leaf boom"))
    }

    #[service]
    pub fn middle(broken_leaf: Leaf) -> Middle {
        MIDDLE_BUILDS.fetch_add(1, Ordering::SeqCst);
        let _ = broken_leaf;
        Middle
    }

    #[service]
    pub fn top(middle: Middle) -> Result<Top, BuildError> {
        TOP_BUILDS.fetch_add(1, Ordering::SeqCst);
        let _ = middle;
        Ok(Top)
    }
}

#[test]
fn typed_transitive_dependency_failure_propagates_without_panic() {
    transitive_failure::LEAF_BUILDS.store(0, Ordering::SeqCst);
    transitive_failure::MIDDLE_BUILDS.store(0, Ordering::SeqCst);
    transitive_failure::TOP_BUILDS.store(0, Ordering::SeqCst);

    let mut services = Services::new();
    services
        .register(transitive_failure::broken_leaf::SERVICE)
        .unwrap();
    services
        .register(transitive_failure::middle::SERVICE)
        .unwrap();
    services.register(transitive_failure::top::SERVICE).unwrap();
    let registry = services.freeze();

    let result = registry
        .resolve_transient::<transitive_failure::Top, coconsole::__internal::TypedServiceInvoker<
            transitive_failure::Top,
            transitive_failure::BuildError,
        >>(transitive_failure::top::SERVICE.identity());
    assert!(
        matches!(
            &result,
            Err(coconsole::ResolveError::Dependency(
                coconsole::TypedInvokeError::Dependency(
                    "middle",
                    coconsole::ResolveError::Dependency(_)
                )
            ))
        ),
        "typed resolution must propagate the transitive dependency failure, got {result:?}"
    );
    let message = format!("{}", result.unwrap_err());
    assert!(
        message.contains("leaf boom"),
        "the failure must attribute the failing dependency, got {message}"
    );
    assert_eq!(transitive_failure::LEAF_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(transitive_failure::MIDDLE_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(transitive_failure::TOP_BUILDS.load(Ordering::SeqCst), 0);

    // The erased path reports the same failure through its Dependency variant.
    let erased = registry.resolve_transient_erased(transitive_failure::top::SERVICE.identity());
    assert!(matches!(
        erased,
        Err(coconsole::ResolveError::Dependency(_))
    ));
}

mod optional_failure {
    use super::{AtomicUsize, Ordering};
    use coconsole::service;

    pub static DEPENDENT_BUILDS: AtomicUsize = AtomicUsize::new(0);

    #[derive(Debug, PartialEq, Eq)]
    pub struct BuildError(pub &'static str);

    impl core::fmt::Display for BuildError {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            f.write_str(self.0)
        }
    }

    impl std::error::Error for BuildError {}

    #[derive(Debug)]
    pub struct Leaf;
    #[derive(Debug)]
    pub struct NeedsOptional(#[allow(dead_code)] pub Option<Leaf>);

    #[service]
    pub fn broken_leaf() -> Result<Leaf, BuildError> {
        Err(BuildError("optional leaf boom"))
    }

    #[service]
    pub fn needs_optional(broken_leaf: Option<Leaf>) -> NeedsOptional {
        DEPENDENT_BUILDS.fetch_add(1, Ordering::SeqCst);
        NeedsOptional(broken_leaf)
    }
}

#[test]
fn typed_present_optional_dependency_failure_propagates_without_panic() {
    optional_failure::DEPENDENT_BUILDS.store(0, Ordering::SeqCst);

    let mut services = Services::new();
    services
        .register(optional_failure::broken_leaf::SERVICE)
        .unwrap();
    services
        .register(optional_failure::needs_optional::SERVICE)
        .unwrap();
    let registry = services.freeze();

    let result = registry.resolve_transient::<
        optional_failure::NeedsOptional,
        coconsole::__internal::TypedServiceInvoker<
            optional_failure::NeedsOptional,
            std::convert::Infallible,
        >,
    >(optional_failure::needs_optional::SERVICE.identity());
    assert!(
        matches!(
            &result,
            Err(coconsole::ResolveError::Dependency(
                coconsole::TypedInvokeError::Dependency(
                    "broken_leaf",
                    coconsole::ResolveError::Constructor(_)
                )
            ))
        ),
        "a registered optional dependency whose constructor fails is an error, got {result:?}"
    );
    let message = format!("{}", result.unwrap_err());
    assert!(
        message.contains("optional leaf boom"),
        "the failure must attribute the failing dependency, got {message}"
    );
    assert_eq!(
        optional_failure::DEPENDENT_BUILDS.load(Ordering::SeqCst),
        0,
        "the dependent constructor must not run after dependency resolution fails"
    );
}

mod optional_absent {
    use super::{AtomicUsize, Ordering};
    use coconsole::service;

    pub static DEPENDENT_BUILDS: AtomicUsize = AtomicUsize::new(0);

    #[derive(Debug)]
    pub struct Absent;
    #[derive(Debug)]
    pub struct WithAbsent(pub Option<Absent>);

    #[service]
    pub fn with_absent(absent: Option<Absent>) -> WithAbsent {
        DEPENDENT_BUILDS.fetch_add(1, Ordering::SeqCst);
        WithAbsent(absent)
    }
}

#[test]
fn typed_absent_optional_dependency_resolves_to_none() {
    optional_absent::DEPENDENT_BUILDS.store(0, Ordering::SeqCst);

    let mut services = Services::new();
    services
        .register(optional_absent::with_absent::SERVICE)
        .unwrap();
    let registry = services.freeze();

    let resolved = registry
        .resolve_transient::<
            optional_absent::WithAbsent,
            coconsole::__internal::TypedServiceInvoker<
                optional_absent::WithAbsent,
                std::convert::Infallible,
            >,
        >(optional_absent::with_absent::SERVICE.identity())
        .expect("an absent optional dependency resolves to None");
    assert!(resolved.0.is_none());
    assert_eq!(optional_absent::DEPENDENT_BUILDS.load(Ordering::SeqCst), 1);
}

mod dependent_constructor_error {
    use super::{AtomicUsize, Ordering};
    use coconsole::service;

    pub static DEPENDENT_BUILDS: AtomicUsize = AtomicUsize::new(0);

    #[derive(Debug, PartialEq, Eq)]
    pub struct BuildError(pub &'static str);

    impl core::fmt::Display for BuildError {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            f.write_str(self.0)
        }
    }

    impl std::error::Error for BuildError {}

    #[derive(Debug)]
    pub struct Leaf;
    #[derive(Debug)]
    pub struct Top;

    #[service]
    pub fn good_leaf() -> Result<Leaf, BuildError> {
        Ok(Leaf)
    }

    #[service]
    pub fn failing_top(good_leaf: Leaf) -> Result<Top, BuildError> {
        DEPENDENT_BUILDS.fetch_add(1, Ordering::SeqCst);
        let _ = good_leaf;
        Err(BuildError("top boom"))
    }
}

#[test]
fn typed_dependent_constructor_error_stays_a_constructor_failure() {
    dependent_constructor_error::DEPENDENT_BUILDS.store(0, Ordering::SeqCst);

    let mut services = Services::new();
    services
        .register(dependent_constructor_error::good_leaf::SERVICE)
        .unwrap();
    services
        .register(dependent_constructor_error::failing_top::SERVICE)
        .unwrap();
    let registry = services.freeze();

    let result = registry.resolve_transient::<
        dependent_constructor_error::Top,
        coconsole::__internal::TypedServiceInvoker<
            dependent_constructor_error::Top,
            dependent_constructor_error::BuildError,
        >,
    >(dependent_constructor_error::failing_top::SERVICE.identity());
    assert!(
        matches!(
            &result,
            Err(coconsole::ResolveError::Constructor(
                coconsole::TypedInvokeError::Constructor(dependent_constructor_error::BuildError(
                    "top boom"
                ))
            ))
        ),
        "the dependent constructor's own error stays a constructor failure, got {result:?}"
    );
    assert_eq!(
        dependent_constructor_error::DEPENDENT_BUILDS.load(Ordering::SeqCst),
        1
    );
}

mod singleton_failure {
    use super::{AtomicUsize, Ordering};
    use coconsole::{service, singleton};

    pub static LEAF_BUILDS: AtomicUsize = AtomicUsize::new(0);
    pub static DEPENDENT_BUILDS: AtomicUsize = AtomicUsize::new(0);

    #[derive(Debug, PartialEq, Eq)]
    pub struct BuildError(pub &'static str);

    impl core::fmt::Display for BuildError {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            f.write_str(self.0)
        }
    }

    impl std::error::Error for BuildError {}

    #[derive(Debug)]
    pub struct Leaf;
    #[derive(Debug)]
    pub struct SharedTop;

    #[service]
    pub fn broken_leaf() -> Result<Leaf, BuildError> {
        LEAF_BUILDS.fetch_add(1, Ordering::SeqCst);
        Err(BuildError("singleton leaf boom"))
    }

    #[singleton]
    pub fn shared_top(broken_leaf: Leaf) -> SharedTop {
        DEPENDENT_BUILDS.fetch_add(1, Ordering::SeqCst);
        let _ = broken_leaf;
        SharedTop
    }
}

#[test]
fn typed_singleton_dependency_failure_propagates_without_panic() {
    singleton_failure::LEAF_BUILDS.store(0, Ordering::SeqCst);
    singleton_failure::DEPENDENT_BUILDS.store(0, Ordering::SeqCst);

    let mut services = Services::new();
    services
        .register(singleton_failure::broken_leaf::SERVICE)
        .unwrap();
    services
        .register(singleton_failure::shared_top::SERVICE)
        .unwrap();
    let registry = services.freeze();

    let result = registry.resolve_singleton::<
        singleton_failure::SharedTop,
        coconsole::__internal::TypedServiceInvoker<
            singleton_failure::SharedTop,
            std::convert::Infallible,
        >,
    >(singleton_failure::shared_top::SERVICE.identity());
    assert!(
        matches!(
            &result,
            Err(coconsole::ResolveError::Dependency(
                coconsole::TypedInvokeError::Dependency(
                    "broken_leaf",
                    coconsole::ResolveError::Constructor(_)
                )
            ))
        ),
        "a singleton whose dependency fails must propagate a Dependency error, got {result:?}"
    );
    let message = format!("{}", result.unwrap_err());
    assert!(
        message.contains("singleton leaf boom"),
        "the failure must attribute the failing dependency, got {message}"
    );
    assert_eq!(
        singleton_failure::DEPENDENT_BUILDS.load(Ordering::SeqCst),
        0,
        "the singleton constructor must not run after dependency resolution fails"
    );
    assert_eq!(singleton_failure::LEAF_BUILDS.load(Ordering::SeqCst), 1);

    // A failed singleton initialization is not cached: resolving again
    // retries the dependency (and fails the same way) instead of serving
    // or remembering the failed attempt.
    let retry = registry.resolve_singleton::<
        singleton_failure::SharedTop,
        coconsole::__internal::TypedServiceInvoker<
            singleton_failure::SharedTop,
            std::convert::Infallible,
        >,
    >(singleton_failure::shared_top::SERVICE.identity());
    assert!(
        matches!(
            &retry,
            Err(coconsole::ResolveError::Dependency(
                coconsole::TypedInvokeError::Dependency(
                    "broken_leaf",
                    coconsole::ResolveError::Constructor(_)
                )
            ))
        ),
        "retrying the singleton must propagate the dependency failure again, got {retry:?}"
    );
    assert_eq!(singleton_failure::LEAF_BUILDS.load(Ordering::SeqCst), 2);
    assert_eq!(
        singleton_failure::DEPENDENT_BUILDS.load(Ordering::SeqCst),
        0,
        "the singleton constructor must still not run on retry"
    );
}

mod dependent_no_display {
    use super::{AtomicUsize, Ordering};
    use coconsole::service;

    pub static LEAF_BUILDS: AtomicUsize = AtomicUsize::new(0);
    pub static DEPENDENT_BUILDS: AtomicUsize = AtomicUsize::new(0);

    /// Deliberately implements neither `Display` nor `Error`.
    pub struct NoDisplayError;

    #[derive(Debug)]
    pub struct Leaf;
    #[derive(Debug)]
    pub struct Top;

    #[service]
    pub fn silent_leaf() -> Result<Leaf, NoDisplayError> {
        LEAF_BUILDS.fetch_add(1, Ordering::SeqCst);
        Err(NoDisplayError)
    }

    #[service]
    pub fn after_silent(silent_leaf: Leaf) -> Top {
        DEPENDENT_BUILDS.fetch_add(1, Ordering::SeqCst);
        let _ = silent_leaf;
        Top
    }
}

#[test]
fn typed_dependent_accepts_dependency_error_without_display() {
    dependent_no_display::LEAF_BUILDS.store(0, Ordering::SeqCst);
    dependent_no_display::DEPENDENT_BUILDS.store(0, Ordering::SeqCst);

    let mut services = Services::new();
    services
        .register(dependent_no_display::silent_leaf::SERVICE)
        .unwrap();
    services
        .register(dependent_no_display::after_silent::SERVICE)
        .unwrap();
    let registry = services.freeze();

    let result = registry
        .resolve_transient::<dependent_no_display::Top, coconsole::__internal::TypedServiceInvoker<
            dependent_no_display::Top,
            std::convert::Infallible,
        >>(dependent_no_display::after_silent::SERVICE.identity());
    assert!(
        matches!(
            &result,
            Err(coconsole::ResolveError::Dependency(
                coconsole::TypedInvokeError::Dependency(
                    "silent_leaf",
                    coconsole::ResolveError::Constructor(_)
                )
            ))
        ),
        "a dependency error without Display still propagates as a Dependency failure, got {result:?}"
    );
    let message = format!("{}", result.unwrap_err());
    assert!(
        message.contains("constructor returned an error"),
        "errors without Display keep the generic erased message, got {message}"
    );
    assert_eq!(dependent_no_display::LEAF_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(
        dependent_no_display::DEPENDENT_BUILDS.load(Ordering::SeqCst),
        0,
        "the dependent constructor must not run after dependency resolution fails"
    );
}

mod two_dependencies {
    use super::{AtomicUsize, Ordering};
    use coconsole::service;

    pub static TOP_BUILDS: AtomicUsize = AtomicUsize::new(0);

    #[derive(Debug, PartialEq, Eq)]
    pub struct BuildError(pub &'static str);

    impl core::fmt::Display for BuildError {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            f.write_str(self.0)
        }
    }

    impl std::error::Error for BuildError {}

    #[derive(Debug)]
    pub struct Leaf;
    #[derive(Debug)]
    pub struct Top;

    #[service]
    pub fn first() -> Result<Leaf, BuildError> {
        Ok(Leaf)
    }

    #[service]
    pub fn second() -> Result<Leaf, BuildError> {
        Err(BuildError("second boom"))
    }

    #[service]
    pub fn both(first: Leaf, second: Leaf) -> Top {
        TOP_BUILDS.fetch_add(1, Ordering::SeqCst);
        let _ = (first, second);
        Top
    }
}

#[test]
fn typed_failure_attributes_the_failing_dependency_key() {
    two_dependencies::TOP_BUILDS.store(0, Ordering::SeqCst);

    let mut services = Services::new();
    services.register(two_dependencies::first::SERVICE).unwrap();
    services
        .register(two_dependencies::second::SERVICE)
        .unwrap();
    services.register(two_dependencies::both::SERVICE).unwrap();
    let registry = services.freeze();

    let typed =
        registry
            .resolve_transient::<two_dependencies::Top, coconsole::__internal::TypedServiceInvoker<
                two_dependencies::Top,
                std::convert::Infallible,
            >>(two_dependencies::both::SERVICE.identity());
    assert!(
        matches!(
            &typed,
            Err(coconsole::ResolveError::Dependency(
                coconsole::TypedInvokeError::Dependency(
                    "second",
                    coconsole::ResolveError::Constructor(_)
                )
            ))
        ),
        "the failure must name the failing dependency key, got {typed:?}"
    );
    let typed_message = format!("{}", typed.unwrap_err());
    assert!(
        typed_message.contains("dependency 'second'") && typed_message.contains("second boom"),
        "typed message must attribute the failing dependency, got {typed_message}"
    );
    assert_eq!(two_dependencies::TOP_BUILDS.load(Ordering::SeqCst), 0);

    // Erased resolution attributes the same key with the same rendered message.
    let erased = registry.resolve_transient_erased(two_dependencies::both::SERVICE.identity());
    assert!(matches!(
        &erased,
        Err(coconsole::ResolveError::Dependency(_))
    ));
    let erased_message = format!("{}", erased.unwrap_err());
    assert_eq!(
        erased_message, typed_message,
        "typed and erased dependency failures render identically"
    );
}

mod source_preservation {
    use super::{AtomicUsize, Ordering};
    use coconsole::{service, singleton};

    pub static LEAF_BUILDS: AtomicUsize = AtomicUsize::new(0);
    pub static MID_BUILDS: AtomicUsize = AtomicUsize::new(0);
    pub static TOP_BUILDS: AtomicUsize = AtomicUsize::new(0);

    #[derive(Debug)]
    pub struct RootError;

    impl core::fmt::Display for RootError {
        fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            formatter.write_str("root boom")
        }
    }

    impl std::error::Error for RootError {}

    #[derive(Debug)]
    pub struct OuterError(pub RootError);

    impl core::fmt::Display for OuterError {
        fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            formatter.write_str("outer boom")
        }
    }

    impl std::error::Error for OuterError {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            Some(&self.0)
        }
    }

    /// Implements `Display` but deliberately not `Error`.
    #[derive(Debug)]
    pub struct DisplayOnlyError;

    impl core::fmt::Display for DisplayOnlyError {
        fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            formatter.write_str("display-only boom")
        }
    }

    /// Implements neither `Display` nor `Error`.
    #[derive(Debug)]
    pub struct OpaqueError;

    /// Implements Error but cannot cross the erased Send + Sync boundary.
    #[derive(Debug)]
    pub struct LocalOnlyError(std::rc::Rc<()>);

    impl core::fmt::Display for LocalOnlyError {
        fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            let _ = &self.0;
            formatter.write_str("local-only boom")
        }
    }

    impl std::error::Error for LocalOnlyError {}

    /// A Send + Sync error whose Display output changes on every render.
    #[derive(Debug)]
    pub struct ChangingError(std::sync::Arc<AtomicUsize>);

    impl core::fmt::Display for ChangingError {
        fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            write!(
                formatter,
                "changing boom {}",
                self.0.fetch_add(1, Ordering::SeqCst)
            )
        }
    }

    impl std::error::Error for ChangingError {}

    #[derive(Debug)]
    pub struct Leaf;
    #[derive(Debug)]
    pub struct Mid;
    #[derive(Debug)]
    pub struct Top;

    #[service]
    pub fn leaf() -> Result<Leaf, OuterError> {
        LEAF_BUILDS.fetch_add(1, Ordering::SeqCst);
        Err(OuterError(RootError))
    }

    #[service]
    pub fn mid(leaf: Leaf) -> Mid {
        MID_BUILDS.fetch_add(1, Ordering::SeqCst);
        let _ = leaf;
        Mid
    }

    #[service]
    pub fn top(mid: Mid) -> Top {
        TOP_BUILDS.fetch_add(1, Ordering::SeqCst);
        let _ = mid;
        Top
    }

    #[service]
    pub fn display_leaf() -> Result<Leaf, DisplayOnlyError> {
        Err(DisplayOnlyError)
    }

    #[service]
    pub fn opaque_leaf() -> Result<Leaf, OpaqueError> {
        Err(OpaqueError)
    }

    #[service]
    pub fn unit_leaf() -> Result<Leaf, ()> {
        Err(())
    }

    #[service]
    pub fn local_only_leaf() -> Result<Leaf, LocalOnlyError> {
        Err(LocalOnlyError(std::rc::Rc::new(())))
    }

    #[service]
    pub fn changing_leaf() -> Result<Leaf, ChangingError> {
        Err(ChangingError(std::sync::Arc::new(AtomicUsize::new(0))))
    }

    #[derive(Debug)]
    pub struct SharedLeaf;

    #[singleton]
    pub fn shared_leaf() -> Result<SharedLeaf, OuterError> {
        Err(OuterError(RootError))
    }

    #[service]
    pub fn boxed_leaf() -> Result<Leaf, Box<dyn std::error::Error + Send + Sync>> {
        Err(Box::new(OuterError(RootError)))
    }
}

#[test]
fn erased_constructor_error_source_survives_direct_and_transitive_paths() {
    source_preservation::LEAF_BUILDS.store(0, Ordering::SeqCst);
    source_preservation::MID_BUILDS.store(0, Ordering::SeqCst);
    source_preservation::TOP_BUILDS.store(0, Ordering::SeqCst);

    let mut services = Services::new();
    services
        .register(source_preservation::leaf::SERVICE)
        .unwrap();
    services
        .register(source_preservation::mid::SERVICE)
        .unwrap();
    services
        .register(source_preservation::top::SERVICE)
        .unwrap();
    services
        .register(source_preservation::display_leaf::SERVICE)
        .unwrap();
    services
        .register(source_preservation::opaque_leaf::SERVICE)
        .unwrap();
    services
        .register(source_preservation::unit_leaf::SERVICE)
        .unwrap();
    services
        .register(source_preservation::local_only_leaf::SERVICE)
        .unwrap();
    services
        .register(source_preservation::changing_leaf::SERVICE)
        .unwrap();
    services
        .register(source_preservation::shared_leaf::SERVICE)
        .unwrap();
    services
        .register(source_preservation::boxed_leaf::SERVICE)
        .unwrap();
    let registry = services.freeze();

    // Direct: the concrete error (and its own source) stays inspectable
    // after erasure, with the user-facing message unchanged.
    let direct = registry
        .resolve_transient_erased(source_preservation::leaf::SERVICE.identity())
        .unwrap_err();
    assert!(
        matches!(direct, coconsole::ResolveError::Constructor(_)),
        "direct failure must be a constructor failure, got {direct:?}"
    );
    assert_eq!(
        format!("{direct}"),
        "service constructor failed: outer boom"
    );
    let outer = find_in_chain::<source_preservation::OuterError>(&direct)
        .expect("direct erased failure must retain the original error as a source");
    assert!(
        outer
            .source()
            .is_some_and(|root| format!("{root}") == "root boom"),
        "the original error's own source must survive erasure"
    );

    // Transitive: the dependency path stays in the message and the leaf
    // error stays inspectable at the end of the chain.
    let transitive = registry
        .resolve_transient_erased(source_preservation::top::SERVICE.identity())
        .unwrap_err();
    assert!(
        matches!(transitive, coconsole::ResolveError::Dependency(_)),
        "transitive failure must be a dependency failure, got {transitive:?}"
    );
    let message = format!("{transitive}");
    assert!(
        message.contains("dependency 'mid'") && message.contains("dependency 'leaf'"),
        "transitive message must keep the dependency path, got {message}"
    );
    assert!(
        message.contains("outer boom"),
        "transitive message must keep the constructor message, got {message}"
    );
    assert!(
        find_in_chain::<source_preservation::OuterError>(&transitive).is_some(),
        "transitive erased failure must retain the leaf error as a source"
    );
    assert!(
        find_in_chain::<source_preservation::RootError>(&transitive).is_some(),
        "transitive erased failure must retain the root cause in the chain"
    );
    assert_eq!(source_preservation::MID_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(source_preservation::TOP_BUILDS.load(Ordering::SeqCst), 0);

    // Singleton erased direct: the shared cache slot reports the same
    // preserved source, and the failure is not cached as an instance.
    let shared = registry
        .resolve_singleton_erased(source_preservation::shared_leaf::SERVICE.identity())
        .unwrap_err();
    assert!(
        matches!(shared, coconsole::ResolveError::Constructor(_)),
        "singleton erased failure must be a constructor failure, got {shared:?}"
    );
    assert!(
        find_in_chain::<source_preservation::OuterError>(&shared).is_some(),
        "singleton erased failure must retain the original error"
    );

    // Optional erased: a registered failing constructor is an error
    // carrying the source, never `None`.
    let optional = registry
        .resolve_optional_transient_erased(source_preservation::leaf::SERVICE.identity())
        .unwrap_err();
    assert!(
        matches!(optional, coconsole::ResolveError::Constructor(_)),
        "optional erased failure must be a constructor failure, got {optional:?}"
    );
    assert!(
        find_in_chain::<source_preservation::OuterError>(&optional).is_some(),
        "optional erased failure must retain the original error"
    );

    // A declared `Box<dyn Error + Send + Sync>` error type keeps its
    // message and the boxed error as the erased source.
    let boxed = registry
        .resolve_transient_erased(source_preservation::boxed_leaf::SERVICE.identity())
        .unwrap_err();
    assert_eq!(format!("{boxed}"), "service constructor failed: outer boom");
    assert!(
        find_in_chain::<source_preservation::OuterError>(&boxed).is_some(),
        "declared boxed error must retain the original error"
    );
    assert!(
        find_in_chain::<source_preservation::RootError>(&boxed).is_some(),
        "declared boxed error must retain the root cause"
    );

    // Message-only fallbacks: Display-only, opaque, and unit errors compile
    // and erase to a message with no source.
    let display_only = registry
        .resolve_transient_erased(source_preservation::display_leaf::SERVICE.identity())
        .unwrap_err();
    assert_eq!(
        format!("{display_only}"),
        "service constructor failed: display-only boom"
    );
    let coconsole::ResolveError::Constructor(erased) = &display_only else {
        panic!("display-only failure must be a constructor failure");
    };
    assert!(
        erased.source().is_none(),
        "Display-only errors are message-only"
    );

    // An Error without Send + Sync uses the explicitly documented
    // message-only fallback across erased resolution.
    let local_only = registry
        .resolve_transient_erased(source_preservation::local_only_leaf::SERVICE.identity())
        .unwrap_err();
    assert_eq!(
        format!("{local_only}"),
        "service constructor failed: local-only boom"
    );
    let coconsole::ResolveError::Constructor(erased) = &local_only else {
        panic!("local-only failure must be a constructor failure");
    };
    assert!(
        erased.source().is_none(),
        "Error without Send + Sync uses the message-only erased fallback"
    );

    // Equality uses the immutable source-message snapshot captured at
    // erasure, even if the retained source's Display output later changes.
    let changing = registry
        .resolve_transient_erased(source_preservation::changing_leaf::SERVICE.identity())
        .unwrap_err();
    let coconsole::ResolveError::Constructor(erased) = &changing else {
        panic!("changing failure must be a constructor failure");
    };
    let cause = erased.source().expect("Send + Sync source is retained");
    assert_ne!(format!("{cause}"), format!("{cause}"));
    assert!(erased == erased, "equality must remain reflexive");

    for identity in [
        source_preservation::opaque_leaf::SERVICE.identity(),
        source_preservation::unit_leaf::SERVICE.identity(),
    ] {
        let failure = registry.resolve_transient_erased(identity).unwrap_err();
        assert_eq!(
            format!("{failure}"),
            "service constructor failed: constructor returned an error",
            "errors without Display keep the generic message"
        );
        let coconsole::ResolveError::Constructor(erased) = &failure else {
            panic!("opaque failure must be a constructor failure");
        };
        assert!(erased.source().is_none(), "opaque errors are message-only");
    }
}
