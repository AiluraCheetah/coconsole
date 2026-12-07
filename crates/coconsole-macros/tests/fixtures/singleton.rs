// Re-export through an intermediate module to exercise renamed facade paths.
mod api {
    pub use ::renamed_facade::singleton;
}

mod services {
    use crate::api::singleton;

    // The fixture harness aliases the facade crate as `renamed_facade`.
    mod renamed_facade {
        mod __internal {}
    }

    // The counter proves declaring/reading the descriptor never calls the constructor.
    pub static CONSTRUCTIONS: ::std::sync::atomic::AtomicUsize =
        ::std::sync::atomic::AtomicUsize::new(0);

    pub struct Store {
        pub name: &'static str,
    }

    #[singleton]
    pub fn store() -> Store {
        CONSTRUCTIONS.fetch_add(1, ::std::sync::atomic::Ordering::SeqCst);
        Store { name: "store" }
    }

    // Keep cfg attributes on generated companions; this constructor must be removed.
    #[cfg(any())]
    #[singleton]
    pub fn disabled() -> Store {
        panic!("declaration must not invoke constructors")
    }
}

use services::store as make_store;

fn main() {
    // Descriptor generation is declaration-only and must not initialize services.
    assert_eq!(
        services::CONSTRUCTIONS.load(::std::sync::atomic::Ordering::SeqCst),
        0
    );
    // The user-written constructor remains callable and increments only on invocation.
    let value = make_store();
    assert_eq!(
        services::CONSTRUCTIONS.load(::std::sync::atomic::Ordering::SeqCst),
        1
    );
    assert_eq!(value.name, "store");
    // The constructor's generated companion exposes singleton lifetime metadata.
    let descriptor = make_store::SERVICE;
    assert_eq!(descriptor.identity().name(), "store");
    assert_eq!(
        descriptor.lifetime(),
        renamed_facade::__internal::ServiceLifetime::Singleton
    );
    assert!(descriptor.dependencies().is_empty());
}
