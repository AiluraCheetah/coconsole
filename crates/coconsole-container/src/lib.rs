//! Parser-neutral service descriptor contracts and declarative composition.
//!
//! The registry records generated declarations only. It does not resolve or
//! execute services.

/// Lifetime of a declared service.
///
/// Transient services are consumed as owned `T`. Singleton services are shared
/// as `Arc<T>`. No other lifetimes are part of the initial contract.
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

/// Typed identity of a declared service.
///
/// The type parameter carries the service type at the declaration site. The
/// name is a stable, parser-neutral identifier for inspection and diagnostics.
#[derive(Debug, Eq, PartialEq, Hash)]
pub struct ServiceIdentity<T: ?Sized> {
    name: &'static str,
    _service: core::marker::PhantomData<fn() -> T>,
}

impl<T: ?Sized> Copy for ServiceIdentity<T> {}

impl<T: ?Sized> Clone for ServiceIdentity<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> ServiceIdentity<T> {
    /// Creates a typed service identity.
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            _service: core::marker::PhantomData,
        }
    }

    /// The stable service name.
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Erases the service type for heterogeneous dependency lists.
    pub const fn as_ref(&self) -> ServiceIdentityRef {
        ServiceIdentityRef { name: self.name }
    }
}

/// Type-erased service identity used by ordered dependency requests.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ServiceIdentityRef {
    name: &'static str,
}

impl ServiceIdentityRef {
    /// The stable service name.
    pub const fn name(&self) -> &'static str {
        self.name
    }
}

/// One ordered dependency request declared by a service constructor.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct DependencyRequest {
    identity: ServiceIdentityRef,
    kind: DependencyKind,
}

impl DependencyRequest {
    /// Declares a required dependency.
    pub const fn required(identity: ServiceIdentityRef) -> Self {
        Self {
            identity,
            kind: DependencyKind::Required,
        }
    }

    /// Declares an optional dependency.
    pub const fn optional(identity: ServiceIdentityRef) -> Self {
        Self {
            identity,
            kind: DependencyKind::Optional,
        }
    }

    /// The requested service identity.
    pub const fn identity(&self) -> ServiceIdentityRef {
        self.identity
    }

    /// Whether the dependency is required or optional.
    pub const fn kind(&self) -> DependencyKind {
        self.kind
    }
}

/// Opaque invocation contract carried by a service descriptor.
///
/// Generated code constructs this value; consumers inspect the descriptor
/// without calling it. The wrapped value is intentionally not executable
/// through this contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Invocation<I> {
    inner: I,
}

impl<I> Invocation<I> {
    /// Wraps a generated invocation contract.
    pub const fn new(inner: I) -> Self {
        Self { inner }
    }

    /// Borrows the opaque invocation contract.
    pub const fn as_inner(&self) -> &I {
        &self.inner
    }
}

/// Parser-neutral metadata for one declared service.
///
/// The descriptor is inspectable without executing constructor code. The
/// invocation contract is opaque and type-checked at the declaration site.
#[derive(Debug)]
pub struct ServiceDescriptor<T: ?Sized, I> {
    identity: ServiceIdentity<T>,
    lifetime: ServiceLifetime,
    constructor_mode: ConstructorMode,
    dependencies: &'static [DependencyRequest],
    invocation: Invocation<I>,
    generated: bool,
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
        }
    }
}

impl<T: ?Sized, I> ServiceDescriptor<T, I> {
    /// Creates a service descriptor with its opaque invocation contract.
    pub const fn new(
        identity: ServiceIdentity<T>,
        lifetime: ServiceLifetime,
        constructor_mode: ConstructorMode,
        dependencies: &'static [DependencyRequest],
        invocation: I,
    ) -> Self {
        Self {
            identity,
            lifetime,
            constructor_mode,
            dependencies,
            invocation: Invocation::new(invocation),
            generated: false,
        }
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
        Self {
            identity,
            lifetime,
            constructor_mode,
            dependencies,
            invocation: Invocation::new(invocation),
            generated: true,
        }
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

/// Error returned when a service descriptor cannot be registered.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceRegistrationError {
    /// The descriptor was created manually instead of by a service attribute.
    NotGenerated { name: &'static str },
    /// A declaration with the same key is already registered.
    Duplicate { name: &'static str },
}

impl ServiceRegistrationError {
    /// Name of the rejected service declaration.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::NotGenerated { name } | Self::Duplicate { name } => name,
        }
    }
}

impl core::fmt::Display for ServiceRegistrationError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotGenerated { name } => write!(formatter, "service '{name}' is not generated"),
            Self::Duplicate { name } => write!(formatter, "service '{name}' is already registered"),
        }
    }
}

impl std::error::Error for ServiceRegistrationError {}

/// Declarative set of generated service registrations.
#[derive(Clone, Debug, Default)]
pub struct Services {
    names: Vec<&'static str>,
}

impl Services {
    /// Creates an empty service composition.
    pub const fn new() -> Self {
        Self { names: Vec::new() }
    }

    /// Registers one declaration without constructing its service.
    pub fn register<T: ?Sized, I>(
        &mut self,
        service: ServiceDescriptor<T, I>,
    ) -> Result<(), ServiceRegistrationError> {
        let name = service.identity().name();
        if !service.generated {
            return Err(ServiceRegistrationError::NotGenerated { name });
        }
        if self.names.contains(&name) {
            return Err(ServiceRegistrationError::Duplicate { name });
        }
        self.names.push(name);
        Ok(())
    }

    /// Number of registered service declarations.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Whether no service declarations have been registered.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Whether a declaration with the given generated key is registered.
    pub fn contains(&self, name: &str) -> bool {
        self.names.contains(&name)
    }
}
