//! Typed views onto an existing singleton; bindings never cache an instance.

use std::{any::Any, error::Error, fmt, sync::Arc};

use crate::{
    Entry, EntryPayload, FrozenServices, ResolveError, ServiceDescriptor, ServiceIdentity,
    SyncTransientConstructor,
};

/// Constructor failure with its original error retained behind a trait object.
#[derive(Debug)]
pub struct ConstructorFailure(Box<dyn Error>);

impl fmt::Display for ConstructorFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl Error for ConstructorFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.0.as_ref())
    }
}

/// Trait bindings share the same error variants as concrete resolutions.
pub type TraitResolveError = ResolveError<ConstructorFailure>;

type ResolveBinding<T> = fn(&FrozenServices) -> Result<Arc<T>, TraitResolveError>;

#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct GeneratedBinding {
    pub(crate) name: &'static str,
    erase: fn() -> Box<dyn Any>,
}

impl GeneratedBinding {
    pub(crate) fn entry(self) -> Entry {
        Entry {
            name: self.name,
            payload: EntryPayload::Binding((self.erase)()),
        }
    }
}

/// ABI for generated registrations only; not a user-defined factory protocol.
#[doc(hidden)]
pub const fn generated_binding(
    name: &'static str,
    erase: fn() -> Box<dyn Any>,
) -> GeneratedBinding {
    GeneratedBinding { name, erase }
}

/// Store the macro's typed resolver, not an instance of the service.
#[doc(hidden)]
pub fn erase_binding<T: ?Sized + 'static>(resolve: ResolveBinding<T>) -> Box<dyn Any> {
    Box::new(resolve)
}

/// Resolve the original cached singleton and erase only the constructor error.
#[doc(hidden)]
pub fn resolve_binding_target<T, I>(
    services: &FrozenServices,
    identity: ServiceIdentity<T>,
) -> Result<Arc<T>, TraitResolveError>
where
    T: 'static,
    I: SyncTransientConstructor<T> + 'static,
    I::Error: Into<Box<dyn Error>>,
{
    services
        .resolve_singleton::<T, I>(identity)
        .map_err(|error| error.map_constructor(|error| ConstructorFailure(error.into())))
}

impl<T: ?Sized, I> ServiceDescriptor<T, I> {
    /// Attach only the views emitted by the singleton declaration.
    #[doc(hidden)]
    pub const fn with_generated_bindings(mut self, bindings: &'static [GeneratedBinding]) -> Self {
        self.bindings = bindings;
        self
    }
}

impl FrozenServices {
    /// Resolve a declared trait key without naming the implementation or constructor.
    pub fn resolve_singleton_trait<T: ?Sized + 'static>(
        &self,
        name: &'static str,
    ) -> Result<Arc<T>, TraitResolveError> {
        let EntryPayload::Binding(binding) = self.lookup(name)? else {
            return Err(ResolveError::TypeMismatch { name });
        };
        let resolve = binding
            .downcast_ref::<ResolveBinding<T>>()
            .ok_or(ResolveError::TypeMismatch { name })?;
        resolve(self)
    }
}
