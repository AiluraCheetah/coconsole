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
