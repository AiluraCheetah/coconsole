//! Typed and erased service identities.

/// Typed identity of a declared service.
///
/// The type parameter carries the service type at the declaration site. The
/// name is a stable, parser-neutral identifier for inspection and diagnostics.
pub struct ServiceIdentity<T: ?Sized> {
    /// Stable declared name.
    name: &'static str,
    _service: core::marker::PhantomData<fn() -> T>,
}

impl<T: ?Sized> Copy for ServiceIdentity<T> {}

impl<T: ?Sized> Clone for ServiceIdentity<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> PartialEq for ServiceIdentity<T> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl<T: ?Sized> Eq for ServiceIdentity<T> {}

impl<T: ?Sized> core::hash::Hash for ServiceIdentity<T> {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

impl<T: ?Sized> core::fmt::Debug for ServiceIdentity<T> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("ServiceIdentity")
            .field("name", &self.name)
            .finish()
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
    /// Stable declared name.
    name: &'static str,
}

impl ServiceIdentityRef {
    /// Creates a type-erased service identity.
    pub const fn new(name: &'static str) -> Self {
        Self { name }
    }

    /// The stable service name.
    pub const fn name(&self) -> &'static str {
        self.name
    }
}

#[cfg(test)]
mod tests {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash as _, Hasher as _};

    use super::ServiceIdentity;

    #[test]
    fn service_identity_eq_hash_and_debug_use_the_name() {
        let a = ServiceIdentity::<u32>::new("svc");
        let b = ServiceIdentity::<u32>::new("svc");
        let other = ServiceIdentity::<u32>::new("other");

        assert_eq!(a, b);
        assert_ne!(a, other);

        let hash_of = |identity: &ServiceIdentity<u32>| {
            let mut hasher = DefaultHasher::new();
            identity.hash(&mut hasher);
            hasher.finish()
        };
        assert_eq!(hash_of(&a), hash_of(&b));
        assert_ne!(hash_of(&a), hash_of(&other));

        let debug = format!("{a:?}");
        assert!(debug.contains("ServiceIdentity"), "{debug}");
        assert!(debug.contains("svc"), "{debug}");
    }
}
