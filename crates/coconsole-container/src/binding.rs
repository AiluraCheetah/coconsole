//! Typed views onto an existing singleton; bindings never cache an instance.

use std::{any::Any, error::Error, fmt, sync::Arc};

use crate::{
    Entry, EntryPayload, FrozenServices, ResolveError, ServiceDescriptor, ServiceIdentity,
    SyncTransientConstructor,
};
use std::any::TypeId;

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
    pub(crate) target: &'static str,
    pub(crate) type_id: TypeId,
    erase: fn() -> Box<dyn Any + Send + Sync>,
}

impl GeneratedBinding {
    pub(crate) fn entry(binding: &'static Self) -> Entry {
        Entry {
            name: binding.name,
            payload: EntryPayload::Binding {
                binding,
                resolve: (binding.erase)(),
            },
        }
    }
}

/// ABI for generated registrations only; not a user-defined factory protocol.
#[doc(hidden)]
pub const fn generated_binding(
    name: &'static str,
    target: &'static str,
    type_id: TypeId,
    erase: fn() -> Box<dyn Any + Send + Sync>,
) -> GeneratedBinding {
    GeneratedBinding {
        name,
        target,
        type_id,
        erase,
    }
}

impl crate::ServiceDescriptorMetadata for GeneratedBinding {
    fn as_any(&self) -> &dyn core::any::Any {
        self
    }

    fn type_id(&self) -> TypeId {
        self.type_id
    }

    fn lifetime(&self) -> crate::ServiceLifetime {
        crate::ServiceLifetime::Singleton
    }

    fn constructor_mode(&self) -> crate::ConstructorMode {
        crate::ConstructorMode::Sync
    }

    fn dependencies(&self) -> &'static [crate::DependencyRequest] {
        &[]
    }

    fn generated(&self) -> bool {
        true
    }

    fn bindings(&self) -> &'static [GeneratedBinding] {
        &[]
    }

    fn binding_target(&self) -> Option<&'static str> {
        Some(self.target)
    }
}

/// Store the macro's typed resolver, not an instance of the service.
#[doc(hidden)]
pub fn erase_binding<T: ?Sized + 'static>(
    resolve: ResolveBinding<T>,
) -> Box<dyn Any + Send + Sync> {
    Box::new(resolve) as Box<dyn core::any::Any + Send + Sync>
}

/// Resolve the original cached singleton and erase only the constructor error.
#[doc(hidden)]
pub fn resolve_binding_target<T, I>(
    services: &FrozenServices,
    identity: ServiceIdentity<T>,
) -> Result<Arc<T>, TraitResolveError>
where
    T: 'static + Send + Sync,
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
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let EntryPayload::Binding { resolve, .. } = self.lookup(name)? else {
            return Err(ResolveError::TypeMismatch { name });
        };
        let resolve = resolve
            .downcast_ref::<ResolveBinding<T>>()
            .ok_or(ResolveError::TypeMismatch { name })?;
        resolve(self)
    }
}
