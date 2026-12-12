mod api {
    pub use ::renamed_facade::service;
}

mod services {
    use crate::api::service;

    // Alias resolution is tested from the actual expansion site.
    mod renamed_facade {
        mod __internal {}
    }

    pub struct Database {
        pub name: &'static str,
    }

    pub struct Cache {
        pub db: Database,
        pub label: &'static str,
    }

    // A sync transient constructor with no dependencies remains callable.
    #[service]
    pub fn database() -> Database {
        Database { name: "db" }
    }

    // An async transient constructor with no dependencies remains callable.
    #[service]
    pub async fn async_database() -> Database {
        Database { name: "async-db" }
    }

    // A transient constructor captures required and optional dependencies.
    #[service]
    pub fn cache(db: Database, label: Option<&'static str>) -> Cache {
        Cache {
            db,
            label: label.unwrap_or("default"),
        }
    }

    #[service]
    fn private_service() -> Database {
        Database { name: "private" }
    }

    #[service]
    pub(crate) fn crate_service() -> Database {
        Database { name: "crate" }
    }

    #[service]
    pub fn public_service() -> Database {
        Database { name: "public" }
    }

    pub fn touch_private() {
        let _ = private_service();
        let _ = private_service::SERVICE;
        let _ = crate_service();
        let _ = crate_service::SERVICE;
    }

    #[service]
    pub fn straße() -> Database {
        Database { name: "unicode" }
    }

    #[service]
    pub fn strasse() -> Database {
        Database { name: "ascii" }
    }
}

use services::database as make_database;

// The `complete` helper in this fixture source polls a future
// once and panics if the poll is pending, exercising
// single-poll completion of the async transient
// constructor in this fixture source.
fn complete<T>(future: impl ::core::future::Future<Output = T>) -> T {
    let mut pin = ::core::pin::pin!(future);
    let mut ctx = ::core::task::Context::from_waker(::core::task::Waker::noop());
    match pin.as_mut().poll(&mut ctx) {
        ::core::task::Poll::Ready(value) => value,
        ::core::task::Poll::Pending => panic!("fixture future must complete immediately"),
    }
}

fn main() {
    // The original constructor remains callable.
    let built = make_database();
    assert_eq!(built.name, "db");

    // The generated descriptor is inspectable and transient.
    let descriptor = make_database::SERVICE;
    assert_eq!(descriptor.identity().name(), "database");
    assert_eq!(
        descriptor.lifetime(),
        renamed_facade::__internal::ServiceLifetime::Transient
    );
    assert_eq!(
        descriptor.constructor_mode(),
        renamed_facade::__internal::ConstructorMode::Sync
    );
    assert!(descriptor.dependencies().is_empty());
    let _invocation = descriptor.invocation();

    // Async classification is preserved.
    let async_descriptor = services::async_database::SERVICE;
    assert_eq!(
        async_descriptor.constructor_mode(),
        renamed_facade::__internal::ConstructorMode::Async
    );
    let async_built = complete(services::async_database());
    assert_eq!(async_built.name, "async-db");

    // Declared dependencies are captured in order with optionality.
    let cache_descriptor = services::cache::SERVICE;
    let deps = cache_descriptor.dependencies();
    assert_eq!(deps.len(), 2);
    assert_eq!(deps[0].identity().name(), "db");
    assert_eq!(
        deps[0].kind(),
        renamed_facade::__internal::DependencyKind::Required
    );
    assert_eq!(deps[1].identity().name(), "label");
    assert_eq!(
        deps[1].kind(),
        renamed_facade::__internal::DependencyKind::Optional
    );

    // Visibility is preserved on constructors and companions.
    let _ = services::public_service();
    let _ = services::public_service::SERVICE;
    services::touch_private();

    // Unicode and ASCII names both generate companions.
    let _ = services::straße();
    let _ = services::straße::SERVICE;
    let _ = services::strasse();
    let _ = services::strasse::SERVICE;

    // Calling the original constructor still works.
    let cache = services::cache(services::Database { name: "db2" }, Some("hit"));
    assert_eq!(cache.db.name, "db2");
    assert_eq!(cache.label, "hit");
}
