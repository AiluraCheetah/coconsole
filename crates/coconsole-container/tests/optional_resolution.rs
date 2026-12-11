//! Both optional ownership modes distinguish absent keys from registered errors.

use std::{
    any::{Any, TypeId},
    convert::Infallible,
    error::Error,
    future::Future,
    pin::Pin,
    sync::Arc,
};

mod common;

use coconsole_container::{
    ConstructorMode, DependencyRequest, ErasedAsyncFuture, ErasedAsyncServiceInvoker,
    ErasedInvokeError, FrozenServices, GeneratedBinding, ResolveError, ServiceDescriptor,
    ServiceIdentity, ServiceLifetime, Services, TypedAsyncServiceInvoker, TypedInvokeError,
    erase_binding, erase_binding_async, erase_binding_none, generated_binding,
    generated_binding_with_async,
};
use coconsole_test_support::complete;
use common::{Impl, Reader, build_impl, invoke_impl_async};

#[derive(Debug)]
struct Local(Arc<()>);

type Build = fn() -> Local;
type Missing = ResolveError<Infallible>;
type BrokenBuild = fn() -> Result<Local, Missing>;

fn build() -> Local {
    Local(Arc::new(()))
}

fn broken() -> Result<Local, Missing> {
    Err(ResolveError::Missing { name: "nested" })
}

const ABSENT: ServiceIdentity<Local> = ServiceIdentity::new("absent");
const OWNED: ServiceIdentity<Local> = ServiceIdentity::new("owned");
const SHARED: ServiceIdentity<Local> = ServiceIdentity::new("shared");

#[test]
fn only_absence_returns_none_and_required_resolution_still_errors() {
    let registry = Services::new().freeze();

    assert!(
        registry
            .resolve_optional_transient::<_, Build>(ABSENT)
            .unwrap()
            .is_none()
    );
    assert!(
        registry
            .resolve_optional_singleton::<_, Build>(ABSENT)
            .unwrap()
            .is_none()
    );
    let missing = ResolveError::Missing { name: "absent" };
    assert_eq!(
        registry.resolve_transient::<_, Build>(ABSENT).unwrap_err(),
        missing
    );
    assert_eq!(
        registry.resolve_singleton::<_, Build>(ABSENT).unwrap_err(),
        missing
    );
}

#[test]
fn present_values_follow_existing_ownership_and_cache_rules() {
    let mut services = Services::new();
    for (identity, lifetime) in [
        (OWNED, ServiceLifetime::Transient),
        (SHARED, ServiceLifetime::Singleton),
    ] {
        services
            .register(ServiceDescriptor::generated(
                identity,
                lifetime,
                ConstructorMode::Sync,
                &[],
                build as Build,
            ))
            .unwrap();
    }
    let registry = services.freeze();
    let first = registry
        .resolve_optional_transient::<_, Build>(OWNED)
        .unwrap()
        .unwrap();
    let second = registry
        .resolve_optional_transient::<_, Build>(OWNED)
        .unwrap()
        .unwrap();
    assert!(!Arc::ptr_eq(&first.0, &second.0));

    let optional = registry
        .resolve_optional_singleton::<_, Build>(SHARED)
        .unwrap()
        .unwrap();
    let required = registry.resolve_singleton::<_, Build>(SHARED).unwrap();
    assert!(Arc::ptr_eq(&optional, &required));
}

#[test]
fn a_missing_dependency_reported_by_a_registered_constructor_is_still_an_error() {
    let mut services = Services::new();
    for (identity, lifetime) in [
        (OWNED, ServiceLifetime::Transient),
        (SHARED, ServiceLifetime::Singleton),
    ] {
        services
            .register(ServiceDescriptor::generated(
                identity,
                lifetime,
                ConstructorMode::Sync,
                &[],
                broken as BrokenBuild,
            ))
            .unwrap();
    }
    let registry = services.freeze();

    for error in [
        registry
            .resolve_optional_transient::<_, BrokenBuild>(OWNED)
            .unwrap_err(),
        registry
            .resolve_optional_singleton::<_, BrokenBuild>(SHARED)
            .unwrap_err(),
    ] {
        let nested = ResolveError::Missing { name: "nested" };
        assert_eq!(error, ResolveError::Constructor(nested.clone()));
        assert_eq!(
            error
                .source()
                .and_then(|cause| cause.downcast_ref::<Missing>()),
            Some(&nested)
        );
    }
}

fn must_not_run() -> Local {
    panic!("invalid requests must fail before calling the constructor")
}

#[test]
fn registered_incompatible_requests_are_not_absence() {
    let mut services = Services::new();
    let async_owned = ServiceIdentity::<Local>::new("async-owned");
    let async_shared = ServiceIdentity::<Local>::new("async-shared");
    for (identity, lifetime, mode) in [
        (OWNED, ServiceLifetime::Transient, ConstructorMode::Sync),
        (SHARED, ServiceLifetime::Singleton, ConstructorMode::Sync),
        (
            async_owned,
            ServiceLifetime::Transient,
            ConstructorMode::Async,
        ),
        (
            async_shared,
            ServiceLifetime::Singleton,
            ConstructorMode::Async,
        ),
    ] {
        // Technical descriptor fixture: verify the requested mode gate independently.
        services
            .register(ServiceDescriptor::generated(
                identity,
                lifetime,
                mode,
                &[],
                must_not_run as Build,
            ))
            .unwrap();
    }
    let registry = services.freeze();

    let err = registry
        .resolve_optional_transient::<_, Build>(SHARED)
        .unwrap_err();
    assert_eq!(
        err,
        ResolveError::LifetimeMismatch {
            name: "shared",
            found: ServiceLifetime::Singleton
        }
    );
    assert_eq!(
        format!("{err}"),
        "service 'shared' has lifetime Singleton, which does not match the requested resolution"
    );
    let err = registry
        .resolve_optional_singleton::<_, Build>(OWNED)
        .unwrap_err();
    assert_eq!(
        err,
        ResolveError::LifetimeMismatch {
            name: "owned",
            found: ServiceLifetime::Transient
        }
    );
    assert_eq!(
        format!("{err}"),
        "service 'owned' has lifetime Transient, which does not match the requested resolution"
    );
    let err = registry
        .resolve_optional_transient::<_, Build>(async_owned)
        .unwrap_err();
    assert_eq!(
        err,
        ResolveError::ModeMismatch {
            name: "async-owned",
            found: ConstructorMode::Async
        }
    );
    assert_eq!(
        format!("{err}"),
        "service 'async-owned' has constructor mode Async, which does not match the requested invocation"
    );
    let err = registry
        .resolve_optional_singleton::<_, Build>(async_shared)
        .unwrap_err();
    assert_eq!(
        err,
        ResolveError::ModeMismatch {
            name: "async-shared",
            found: ConstructorMode::Async
        }
    );
    assert_eq!(
        format!("{err}"),
        "service 'async-shared' has constructor mode Async, which does not match the requested invocation"
    );
    let err = registry
        .resolve_optional_transient::<_, fn() -> String>(ServiceIdentity::new("owned"))
        .unwrap_err();
    assert_eq!(err, ResolveError::TypeMismatch { name: "owned" });
    assert_eq!(
        format!("{err}"),
        "service 'owned' does not match the requested type"
    );
    let err = registry
        .resolve_optional_singleton::<_, fn() -> String>(ServiceIdentity::new("shared"))
        .unwrap_err();
    assert_eq!(err, ResolveError::TypeMismatch { name: "shared" });
    assert_eq!(
        format!("{err}"),
        "service 'shared' does not match the requested type"
    );
}

const NO_DEPS: &[DependencyRequest] = &[];

fn build_async_one() -> Pin<Box<dyn Future<Output = u32> + Send>> {
    Box::pin(async move { 1 })
}

fn invoke_u32_async<'a>(
    _services: &'a FrozenServices,
) -> Pin<
    Box<dyn Future<Output = Result<u32, TypedInvokeError<std::convert::Infallible>>> + Send + 'a>,
> {
    Box::pin(async move { Ok(1) })
}

const IMPL_ID: ServiceIdentity<Impl> = ServiceIdentity::new("implsvc");

const IMPL_ASYNC_ID: ServiceIdentity<Impl> = ServiceIdentity::new("implsvc_async");

fn erase_reader() -> Box<dyn Any + Send + Sync> {
    erase_binding::<dyn Reader>(|services| {
        match services.resolve_singleton::<_, fn() -> Impl>(IMPL_ID) {
            Ok(arc) => Ok(arc as Arc<dyn Reader>),
            Err(ResolveError::Missing { name }) => Err(ResolveError::Missing { name }),
            Err(_) => Err(ResolveError::Missing { name: "implsvc" }),
        }
    })
}

fn erase_reader_async() -> Box<dyn Any + Send + Sync> {
    erase_binding_async::<dyn Reader>(|services| {
        Box::pin(async move {
            match services
                .resolve_singleton_async::<
                    Impl,
                    TypedAsyncServiceInvoker<Impl, std::convert::Infallible>,
                >(IMPL_ASYNC_ID)
                .await
            {
                Ok(arc) => Ok(arc as Arc<dyn Reader>),
                Err(ResolveError::Missing { name }) => Err(ResolveError::Missing { name }),
                Err(_) => Err(ResolveError::Missing { name: "implsvc_async" }),
            }
        })
    })
}

fn trait_registry() -> FrozenServices {
    let reader = generated_binding(
        "reader",
        "implsvc",
        TypeId::of::<dyn Reader>(),
        erase_reader,
    );
    let bindings: &'static [GeneratedBinding] = Box::leak(Box::new([reader]));
    let reader_async = generated_binding_with_async(
        "reader_async",
        "implsvc_async",
        TypeId::of::<dyn Reader>(),
        ConstructorMode::Async,
        erase_binding_none,
        erase_reader_async,
    );
    let bindings_async: &'static [GeneratedBinding] = Box::leak(Box::new([reader_async]));

    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                IMPL_ID,
                ServiceLifetime::Singleton,
                ConstructorMode::Sync,
                NO_DEPS,
                build_impl as fn() -> Impl,
            )
            .with_generated_bindings(bindings),
        )
        .unwrap();
    services
        .register(
            ServiceDescriptor::generated(
                IMPL_ASYNC_ID,
                ServiceLifetime::Singleton,
                ConstructorMode::Async,
                NO_DEPS,
                TypedAsyncServiceInvoker::<Impl, std::convert::Infallible>(invoke_impl_async),
            )
            .with_generated_bindings(bindings_async),
        )
        .unwrap();
    services.freeze()
}

#[test]
fn optional_trait_variants_return_present_values() {
    let registry = trait_registry();

    let reader: Arc<dyn Reader> = registry
        .resolve_optional_singleton_trait::<dyn Reader>("reader")
        .unwrap()
        .expect("present trait binding");
    assert_eq!(reader.value(), 7);

    let reader =
        complete(registry.resolve_optional_singleton_trait_async::<dyn Reader>("reader_async"))
            .unwrap()
            .expect("present async trait binding");
    assert_eq!(reader.value(), 9);

    assert!(
        registry
            .resolve_optional_singleton_trait::<dyn Reader>("absent")
            .unwrap()
            .is_none()
    );
}

#[test]
fn optional_erased_and_async_variants_return_present_values() {
    const LOCAL: ServiceIdentity<u32> = ServiceIdentity::new("local");

    fn erase_local(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
        Ok(Box::new(11u32))
    }
    fn erase_local_async<'a>(_services: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
        Box::pin(async move { Ok(Box::new(12u32) as Box<dyn Any>) })
    }

    let mut services = Services::new();
    services
        .register(
            ServiceDescriptor::generated(
                LOCAL,
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                NO_DEPS,
                build_one as fn() -> u32,
            )
            .with_erased_invoker(erase_local),
        )
        .unwrap();
    services
        .register(ServiceDescriptor::generated(
            ServiceIdentity::<u32>::new("async_transient"),
            ServiceLifetime::Transient,
            ConstructorMode::Async,
            NO_DEPS,
            TypedAsyncServiceInvoker::<u32, std::convert::Infallible>(invoke_u32_async),
        ))
        .unwrap();
    let async_singleton = ServiceIdentity::<u32>::new("async_singleton");
    services
        .register(
            ServiceDescriptor::generated(
                async_singleton,
                ServiceLifetime::Singleton,
                ConstructorMode::Async,
                NO_DEPS,
                TypedAsyncServiceInvoker::<u32, std::convert::Infallible>(invoke_u32_async),
            )
            .with_erased_async_invoker(erase_local_async as ErasedAsyncServiceInvoker),
        )
        .unwrap();
    let registry = services.freeze();

    assert_eq!(
        registry.resolve_optional_transient_erased(LOCAL).unwrap(),
        Some(11)
    );

    type AsyncInvoker = TypedAsyncServiceInvoker<u32, std::convert::Infallible>;
    assert_eq!(
        complete(
            registry.resolve_optional_transient_async::<u32, AsyncInvoker>(ServiceIdentity::new(
                "async_transient"
            ))
        )
        .unwrap(),
        Some(1)
    );
    assert_eq!(
        complete(registry.resolve_optional_singleton_async::<u32, AsyncInvoker>(async_singleton))
            .unwrap()
            .map(|arc| *arc),
        Some(1)
    );
    let erased_singleton = ServiceIdentity::<u32>::new("async_singleton_erased");
    let mut services2 = Services::new();
    services2
        .register(
            ServiceDescriptor::generated(
                erased_singleton,
                ServiceLifetime::Singleton,
                ConstructorMode::Async,
                NO_DEPS,
                build_async_one as fn() -> Pin<Box<dyn Future<Output = u32> + Send>>,
            )
            .with_erased_async_invoker(erase_local_async as ErasedAsyncServiceInvoker),
        )
        .unwrap();
    let registry2 = services2.freeze();
    assert_eq!(
        complete(registry2.resolve_optional_singleton_erased_async(erased_singleton))
            .unwrap()
            .map(|arc| *arc),
        Some(12)
    );
}

fn build_one() -> u32 {
    1
}
