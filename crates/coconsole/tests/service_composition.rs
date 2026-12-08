use coconsole::__internal::{ConstructorMode, ServiceDescriptor, ServiceIdentity, ServiceLifetime};
use coconsole::{ServiceRegistrationError, Services};
use std::sync::atomic::{AtomicUsize, Ordering};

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
