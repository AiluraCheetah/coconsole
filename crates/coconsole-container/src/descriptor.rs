//! Service descriptors: lifetime, constructor mode, and the typed
//! descriptor carrying a service's invocation contract.

use std::any::{Any, TypeId};
use std::future::Future;
use std::pin::Pin;

use crate::{
    DependencyRequest, ErasedAsyncServiceInvoker, ErasedInvokeError, ErasedServiceInvoker,
    FrozenServices, GeneratedBinding, Invocation, ServiceDescriptorMetadata, ServiceIdentity,
};

/// Lifetime of a declared service.
///
/// Transient services are consumed as owned `T`; singleton services are
/// shared as `Arc<T>`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ServiceLifetime {
    /// A new owned instance is constructed for each resolution.
    Transient,
    /// One shared instance is constructed lazily and reused after success.
    Singleton,
}

/// Construction mode declared by a service constructor.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ConstructorMode {
    /// The constructor runs synchronously.
    Sync,
    /// The constructor is asynchronous. Polling/execution is external.
    Async,
}

/// Whether a dependency must be present for resolution to succeed.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum DependencyKind {
    /// Resolution fails when the dependency is absent.
    Required,
    /// Resolution returns `None` only when the dependency is absent.
    Optional,
}

/// Parser-neutral metadata for one declared service.
///
/// The descriptor is inspectable without executing constructor code. The
/// invocation contract is opaque and type-checked at the declaration site.
pub struct ServiceDescriptor<T: ?Sized, I> {
    /// Declared service identity.
    pub(crate) identity: ServiceIdentity<T>,
    /// Declared lifetime (transient or singleton).
    pub(crate) lifetime: ServiceLifetime,
    /// Declared constructor mode (sync or async).
    pub(crate) constructor_mode: ConstructorMode,
    /// Ordered dependency requests as declared.
    pub(crate) dependencies: &'static [DependencyRequest],
    /// Opaque invocation contract (not executable through this type).
    pub(crate) invocation: Invocation<I>,
    /// Whether a service declaration macro produced this descriptor.
    pub(crate) generated: bool,
    /// Generated trait bindings published by this entry.
    pub(crate) bindings: &'static [GeneratedBinding],
    /// Erased sync invoker, when the declaration emitted one.
    pub(crate) erased_invoker: Option<ErasedServiceInvoker>,
    /// Erased async invoker, when the declaration emitted one.
    pub(crate) erased_async_invoker: Option<ErasedAsyncServiceInvoker>,
}

impl<T: ?Sized, I: core::fmt::Debug> core::fmt::Debug for ServiceDescriptor<T, I> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("ServiceDescriptor")
            .field("identity", &self.identity)
            .field("lifetime", &self.lifetime)
            .field("constructor_mode", &self.constructor_mode)
            .field("dependencies", &self.dependencies)
            .field("invocation", &self.invocation)
            .field("generated", &self.generated)
            .field("bindings", &self.bindings)
            .field("erased_invoker", &self.erased_invoker)
            .field("erased_async_invoker", &self.erased_async_invoker)
            .finish()
    }
}

impl<T: ?Sized, I: Copy> Copy for ServiceDescriptor<T, I> {}

impl<T: ?Sized, I: Clone> Clone for ServiceDescriptor<T, I> {
    fn clone(&self) -> Self {
        Self {
            identity: self.identity,
            lifetime: self.lifetime,
            constructor_mode: self.constructor_mode,
            dependencies: self.dependencies,
            invocation: self.invocation.clone(),
            generated: self.generated,
            bindings: self.bindings,
            erased_invoker: self.erased_invoker,
            erased_async_invoker: self.erased_async_invoker,
        }
    }
}

impl<T: ?Sized, I: PartialEq> PartialEq for ServiceDescriptor<T, I> {
    fn eq(&self, other: &Self) -> bool {
        self.identity == other.identity
            && self.lifetime == other.lifetime
            && self.constructor_mode == other.constructor_mode
            && self.dependencies == other.dependencies
            && self.invocation == other.invocation
            && self.generated == other.generated
            && self
                .bindings
                .iter()
                .map(|binding| binding.name)
                .eq(other.bindings.iter().map(|binding| binding.name))
    }
}

impl<T: ?Sized, I: Eq> Eq for ServiceDescriptor<T, I> {}

impl<T: ?Sized, I> ServiceDescriptor<T, I> {
    /// Creates a service descriptor with its opaque invocation contract.
    pub const fn new(
        identity: ServiceIdentity<T>,
        lifetime: ServiceLifetime,
        constructor_mode: ConstructorMode,
        dependencies: &'static [DependencyRequest],
        invocation: I,
    ) -> Self {
        Self::construct(
            identity,
            lifetime,
            constructor_mode,
            dependencies,
            invocation,
            false,
        )
    }

    /// Creates a descriptor marked as emitted by a service declaration macro.
    #[doc(hidden)]
    pub const fn generated(
        identity: ServiceIdentity<T>,
        lifetime: ServiceLifetime,
        constructor_mode: ConstructorMode,
        dependencies: &'static [DependencyRequest],
        invocation: I,
    ) -> Self {
        Self::construct(
            identity,
            lifetime,
            constructor_mode,
            dependencies,
            invocation,
            true,
        )
    }

    const fn construct(
        identity: ServiceIdentity<T>,
        lifetime: ServiceLifetime,
        constructor_mode: ConstructorMode,
        dependencies: &'static [DependencyRequest],
        invocation: I,
        generated: bool,
    ) -> Self {
        Self {
            identity,
            lifetime,
            constructor_mode,
            dependencies,
            invocation: Invocation::new(invocation),
            generated,
            bindings: &[],
            erased_invoker: None,
            erased_async_invoker: None,
        }
    }

    /// Attaches the erased synchronous invoker emitted by a service declaration.
    #[doc(hidden)]
    pub const fn with_erased_invoker(mut self, invoker: ErasedServiceInvoker) -> Self {
        self.erased_invoker = Some(invoker);
        self
    }

    /// Attaches the erased asynchronous invoker emitted by an async service declaration.
    #[doc(hidden)]
    pub const fn with_erased_async_invoker(mut self, invoker: ErasedAsyncServiceInvoker) -> Self {
        self.erased_async_invoker = Some(invoker);
        self
    }

    /// The typed service identity.
    pub const fn identity(&self) -> ServiceIdentity<T> {
        self.identity
    }

    /// The declared lifetime.
    pub const fn lifetime(&self) -> ServiceLifetime {
        self.lifetime
    }

    /// The declared constructor mode.
    pub const fn constructor_mode(&self) -> ConstructorMode {
        self.constructor_mode
    }

    /// Ordered dependency requests as declared by the constructor.
    pub const fn dependencies(&self) -> &'static [DependencyRequest] {
        self.dependencies
    }

    /// The opaque invocation contract.
    pub const fn invocation(&self) -> &Invocation<I> {
        &self.invocation
    }
}

impl<T: ?Sized + 'static, I: 'static + Send + Sync> ServiceDescriptorMetadata
    for ServiceDescriptor<T, I>
{
    fn as_any(&self) -> &dyn core::any::Any {
        self
    }

    fn type_id(&self) -> TypeId {
        TypeId::of::<T>()
    }

    fn lifetime(&self) -> ServiceLifetime {
        self.lifetime
    }

    fn constructor_mode(&self) -> ConstructorMode {
        self.constructor_mode
    }

    fn dependencies(&self) -> &'static [DependencyRequest] {
        self.dependencies
    }

    fn generated(&self) -> bool {
        self.generated
    }

    fn bindings(&self) -> &'static [GeneratedBinding] {
        self.bindings
    }

    fn invoke_erased(&self, services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
        match self.erased_invoker {
            Some(invoker) => invoker(services),
            None => Err(ErasedInvokeError::Unsupported),
        }
    }

    fn supports_erased_invoker(&self) -> bool {
        self.erased_invoker.is_some()
    }

    fn invoke_erased_async<'a>(
        &'a self,
        services: &'a FrozenServices,
    ) -> Pin<Box<dyn Future<Output = Result<Box<dyn Any>, ErasedInvokeError>> + Send + 'a>> {
        match self.erased_async_invoker {
            Some(invoker) => invoker(services),
            None => Box::pin(async move { Err(ErasedInvokeError::Unsupported) }),
        }
    }

    fn supports_erased_async_invoker(&self) -> bool {
        self.erased_async_invoker.is_some()
    }
}

impl<T: ?Sized, I> ServiceDescriptor<T, I> {
    /// Attaches only the views emitted by the singleton declaration.
    #[doc(hidden)]
    pub const fn with_generated_bindings(mut self, bindings: &'static [GeneratedBinding]) -> Self {
        self.bindings = bindings;
        self
    }
}

#[cfg(test)]
mod tests {
    use std::any::{Any, TypeId};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::request::DependencyOwnership;
    use crate::{
        DependencyRequest, ErasedAsyncFuture, ErasedAsyncServiceInvoker, ErasedInvokeError,
        FrozenServices, GeneratedBinding, erase_binding_none, generated_binding,
    };

    use super::*;

    struct Database {
        _name: &'static str,
    }

    struct Cache {
        _db: Database,
    }

    static SYNC_CTOR_CALLS: AtomicUsize = AtomicUsize::new(0);
    static ASYNC_CTOR_CALLS: AtomicUsize = AtomicUsize::new(0);

    fn build_database() -> Database {
        SYNC_CTOR_CALLS.fetch_add(1, Ordering::Relaxed);
        Database { _name: "db" }
    }

    async fn build_cache(_db: Database) -> Arc<Cache> {
        ASYNC_CTOR_CALLS.fetch_add(1, Ordering::Relaxed);
        Arc::new(Cache {
            _db: Database { _name: "db" },
        })
    }

    type BuildCache = fn(Database) -> std::future::Ready<Arc<Cache>>;

    const NO_DEPS: &[DependencyRequest] = &[];

    const ONE_DEP: &[DependencyRequest] = &[DependencyRequest::required_typed(
        crate::ServiceIdentityRef::new("db"),
        TypeId::of::<u32>(),
        DependencyOwnership::Owned,
    )];

    fn build_one() -> u32 {
        1
    }

    fn build_two() -> u32 {
        2
    }

    fn descriptor(
        name: &'static str,
        lifetime: ServiceLifetime,
        mode: ConstructorMode,
        deps: &'static [DependencyRequest],
        invocation: fn() -> u32,
        generated: bool,
    ) -> ServiceDescriptor<u32, fn() -> u32> {
        if generated {
            ServiceDescriptor::generated(
                ServiceIdentity::new(name),
                lifetime,
                mode,
                deps,
                invocation,
            )
        } else {
            ServiceDescriptor::new(ServiceIdentity::new(name), lifetime, mode, deps, invocation)
        }
    }

    fn erase_one(_services: &FrozenServices) -> Result<Box<dyn Any>, ErasedInvokeError> {
        Ok(Box::new(1u32))
    }

    fn erase_one_async<'a>(_services: &'a FrozenServices) -> ErasedAsyncFuture<'a> {
        Box::pin(async move { Ok(Box::new(1u32) as Box<dyn Any>) })
    }

    #[test]
    fn descriptor_is_inspectable_without_constructing() {
        // Sync transient: metadata readable, constructor never runs.
        const DB_ID: ServiceIdentity<Database> = ServiceIdentity::new("database");
        const DESCRIPTOR: ServiceDescriptor<Database, fn() -> Database> = ServiceDescriptor::new(
            DB_ID,
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            NO_DEPS,
            build_database,
        );
        assert_eq!(DESCRIPTOR.identity().name(), "database");
        assert_eq!(DESCRIPTOR.lifetime(), ServiceLifetime::Transient);
        assert_eq!(DESCRIPTOR.constructor_mode(), ConstructorMode::Sync);
        assert!(DESCRIPTOR.dependencies().is_empty());
        assert_eq!(SYNC_CTOR_CALLS.load(Ordering::Relaxed), 0);
        let _invocation = DESCRIPTOR.invocation();
        assert_eq!(SYNC_CTOR_CALLS.load(Ordering::Relaxed), 0);

        // Async shared: required vs optional dependencies distinguishable.
        const CACHE_ID: ServiceIdentity<Arc<Cache>> = ServiceIdentity::new("cache");
        const CACHE_DEPS: &[DependencyRequest] = &[
            DependencyRequest::required_typed(
                DB_ID.as_ref(),
                TypeId::of::<Database>(),
                DependencyOwnership::Owned,
            ),
            DependencyRequest::optional_typed(
                ServiceIdentity::<String>::new("feature-flag").as_ref(),
                TypeId::of::<String>(),
                DependencyOwnership::Owned,
            ),
        ];
        const ASYNC_DESCRIPTOR: ServiceDescriptor<Arc<Cache>, BuildCache> = ServiceDescriptor::new(
            CACHE_ID,
            ServiceLifetime::Singleton,
            ConstructorMode::Async,
            CACHE_DEPS,
            |db| std::future::ready(Arc::new(Cache { _db: db })),
        );
        assert_eq!(ASYNC_DESCRIPTOR.identity().name(), "cache");
        assert_eq!(ASYNC_DESCRIPTOR.lifetime(), ServiceLifetime::Singleton);
        assert_eq!(ASYNC_DESCRIPTOR.constructor_mode(), ConstructorMode::Async);
        let deps = ASYNC_DESCRIPTOR.dependencies();
        assert_eq!(deps.len(), 2);
        assert_eq!(deps[0].identity().name(), "database");
        assert_eq!(deps[0].kind(), crate::DependencyKind::Required);
        assert_eq!(deps[1].identity().name(), "feature-flag");
        assert_eq!(deps[1].kind(), crate::DependencyKind::Optional);
        let _invocation = ASYNC_DESCRIPTOR.invocation();
        assert_eq!(ASYNC_CTOR_CALLS.load(Ordering::Relaxed), 0);
        let _ = build_cache;

        // Debug/accessor exactness for generated vs manual descriptors.
        let generated = descriptor(
            "svc",
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            ONE_DEP,
            build_one,
            true,
        );
        let debug = format!("{generated:?}");
        assert!(debug.contains("ServiceDescriptor"), "{debug}");
        assert!(debug.contains("svc"), "{debug}");
        assert!(generated.generated());
        assert_eq!(generated.dependencies(), ONE_DEP);
        assert_eq!(generated.lifetime(), ServiceLifetime::Singleton);
        assert_eq!(generated.constructor_mode(), ConstructorMode::Sync);

        let manual = descriptor(
            "svc",
            ServiceLifetime::Singleton,
            ConstructorMode::Sync,
            ONE_DEP,
            build_one,
            false,
        );
        assert!(!manual.generated());
    }

    #[test]
    fn descriptor_eq_compares_every_field() {
        let base = descriptor(
            "svc",
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            NO_DEPS,
            build_one,
            true,
        );
        assert_eq!(
            base,
            descriptor(
                "svc",
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                NO_DEPS,
                build_one,
                true,
            )
        );

        // Each variant differs from `base` in exactly one compared field.
        let variants = [
            descriptor(
                "other",
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                NO_DEPS,
                build_one,
                true,
            ),
            descriptor(
                "svc",
                ServiceLifetime::Singleton,
                ConstructorMode::Sync,
                NO_DEPS,
                build_one,
                true,
            ),
            descriptor(
                "svc",
                ServiceLifetime::Transient,
                ConstructorMode::Async,
                NO_DEPS,
                build_one,
                true,
            ),
            descriptor(
                "svc",
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                ONE_DEP,
                build_one,
                true,
            ),
            descriptor(
                "svc",
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                NO_DEPS,
                build_two,
                true,
            ),
            descriptor(
                "svc",
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                NO_DEPS,
                build_one,
                false,
            ),
        ];
        for variant in variants {
            assert_ne!(base, variant);
        }

        let binding = generated_binding("reader", "svc", TypeId::of::<u32>(), erase_binding_none);
        let bindings: &'static [GeneratedBinding] = Box::leak(Box::new([binding]));
        assert_ne!(
            base,
            descriptor(
                "svc",
                ServiceLifetime::Transient,
                ConstructorMode::Sync,
                NO_DEPS,
                build_one,
                true,
            )
            .with_generated_bindings(bindings)
        );
    }

    #[test]
    fn descriptor_supports_erased_invokers_iff_attached() {
        let plain = descriptor(
            "svc",
            ServiceLifetime::Transient,
            ConstructorMode::Sync,
            NO_DEPS,
            build_one,
            true,
        );
        assert!(!plain.supports_erased_invoker());
        assert!(!plain.supports_erased_async_invoker());

        let erased = plain.with_erased_invoker(erase_one);
        assert!(erased.supports_erased_invoker());
        assert!(!erased.supports_erased_async_invoker());

        let erased_async =
            plain.with_erased_async_invoker(erase_one_async as ErasedAsyncServiceInvoker);
        assert!(!erased_async.supports_erased_invoker());
        assert!(erased_async.supports_erased_async_invoker());
    }
}
