//! Mutable composition: registering declarations and freezing the registry.

use std::sync::OnceLock;

use crate::ServiceDescriptor;
use crate::binding::generated::GeneratedBinding;
use crate::singleton_slot::SingletonSlot;
use crate::wait_edges::Coordinator;

use super::entries::{Entry, EntryPayload};
use super::errors::ServiceRegistrationError;
use super::frozen::FrozenServices;
use super::traits::ServiceDescriptorMetadata as _;

/// Mutable composition of generated service declarations.
#[derive(Default)]
pub struct Services {
    pub(crate) entries: Vec<Entry>,
}

impl core::fmt::Debug for Services {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("Services")
            .field("names", &self.names())
            .finish()
    }
}

impl Services {
    /// Creates an empty service composition.
    #[doc(hidden)]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Runs an explicit registration function and
    /// freezes only a valid registry, mirroring `Commands::compose` and
    /// `Hooks::compose`. Registration errors propagate instead of
    /// forcing consumers into per-service `.expect()` calls.
    pub fn compose(
        register: impl FnOnce(&mut Self) -> Result<(), ServiceRegistrationError>,
    ) -> Result<FrozenServices, ServiceRegistrationError> {
        let mut services = Self::new();
        register(&mut services)?;
        Ok(services.freeze())
    }

    /// Appends one concrete declaration and its generated binding entries.
    fn push_registered<T: ?Sized + 'static, I: 'static + Send + Sync>(
        &mut self,
        name: &'static str,
        service: ServiceDescriptor<T, I>,
    ) {
        let bindings = service.bindings();
        self.entries.push(Entry {
            name,
            payload: EntryPayload::Service {
                metadata: Box::new(service),
                singleton: Box::new(SingletonSlot::new()),
            },
        });
        self.entries
            .extend(bindings.iter().map(GeneratedBinding::entry));
    }

    /// Registers one declaration without constructing its service.
    #[doc(hidden)]
    pub fn register<T: ?Sized + 'static, I: 'static + Send + Sync>(
        &mut self,
        service: ServiceDescriptor<T, I>,
    ) -> Result<(), ServiceRegistrationError> {
        let name = service.identity().name();
        if !service.generated {
            return Err(ServiceRegistrationError::NotGenerated { name });
        }
        let bindings = service.bindings();
        let names = core::iter::once(name).chain(bindings.iter().map(|binding| binding.name));
        if let Some(name) = names.clone().enumerate().find_map(|(index, name)| {
            (self.contains(name) || names.clone().take(index).any(|earlier| earlier == name))
                .then_some(name)
        }) {
            return Err(ServiceRegistrationError::Duplicate { name });
        }
        self.push_registered(name, service);
        Ok(())
    }

    /// Number of registered keys, including trait bindings.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no service keys have been registered.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether the given service or trait key is registered.
    pub fn contains(&self, name: &str) -> bool {
        self.entries.iter().any(|entry| entry.name == name)
    }

    /// Explicitly replaces an already registered generated descriptor before freeze.
    ///
    /// This is the sole replacement entry point. The descriptor's key must
    /// name a concrete service: a generated trait binding is a view onto its
    /// concrete service, not a replacement target, so naming a binding key
    /// fails with [`ServiceRegistrationError::Binding`]; replace the concrete
    /// service instead and carry the desired bindings on the replacement.
    /// Replacing a missing key fails with
    /// [`ServiceRegistrationError::Missing`]. Ordinary duplicate registration
    /// remains rejected by [`Self::register`].
    ///
    /// The candidate's keys are validated against the registry that remains
    /// after the old declaration is removed, and every check runs before the
    /// registry changes: a rejected replacement leaves the original
    /// registration untouched. A successful replacement removes the whole
    /// old declaration, including its generated trait bindings, and registers
    /// the replacement with a fresh singleton cache.
    ///
    /// Freeze consumes this composition, so replacement after freeze is not
    /// expressible:
    ///
    /// ```compile_fail,E0599
    /// use coconsole_container::{ConstructorMode, ServiceDescriptor, ServiceIdentity, ServiceLifetime, Services};
    ///
    /// struct App;
    /// fn build() -> App { App }
    ///
    /// let mut services = Services::new();
    /// services.register(ServiceDescriptor::generated(
    ///     ServiceIdentity::<App>::new("app"),
    ///     ServiceLifetime::Transient,
    ///     ConstructorMode::Sync,
    ///     &[],
    ///     build as fn() -> App,
    /// )).unwrap();
    /// let mut registry = services.freeze();
    /// registry.replace(ServiceDescriptor::generated(
    ///     ServiceIdentity::<App>::new("app"),
    ///     ServiceLifetime::Transient,
    ///     ConstructorMode::Sync,
    ///     &[],
    ///     build as fn() -> App,
    /// )).unwrap();
    /// ```
    pub fn replace<T: ?Sized + 'static, I: 'static + Send + Sync>(
        &mut self,
        service: ServiceDescriptor<T, I>,
    ) -> Result<(), ServiceRegistrationError> {
        let name = service.identity().name();
        if !service.generated {
            return Err(ServiceRegistrationError::NotGenerated { name });
        }
        let Some(existing) = self.entries.iter().find(|entry| entry.name == name) else {
            return Err(ServiceRegistrationError::Missing { name });
        };
        let EntryPayload::Service { metadata, .. } = &existing.payload else {
            return Err(ServiceRegistrationError::Binding { name });
        };

        // Collect the names owned by the currently registered declaration,
        let old_names: Vec<&'static str> = core::iter::once(name)
            .chain(metadata.bindings().iter().map(|binding| binding.name))
            .collect();

        // Validate the candidate's keys against the entries that remain:
        let mut seen: Vec<&'static str> = Vec::new();
        for new_name in core::iter::once(name).chain(service.bindings().iter().map(|b| b.name)) {
            if seen.contains(&new_name) {
                return Err(ServiceRegistrationError::Duplicate { name: new_name });
            }
            seen.push(new_name);
            if !old_names.contains(&new_name) && self.contains(new_name) {
                return Err(ServiceRegistrationError::Duplicate { name: new_name });
            }
        }

        // Every check passed before this point; only now does the registry
        // change, so a rejected replacement is atomic.
        self.entries
            .retain(|entry| !old_names.contains(&entry.name));

        self.push_registered(name, service);
        Ok(())
    }

    /// Consumes this composition and seals it as an immutable registry.
    #[must_use]
    #[doc(hidden)]
    pub fn freeze(self) -> FrozenServices {
        let coordinator = Coordinator::new();
        for entry in &self.entries {
            if let EntryPayload::Service { singleton, .. } = &entry.payload {
                singleton.set_coordinator(&coordinator);
            }
        }
        FrozenServices {
            entries: self.entries,
            graph_validation: OnceLock::new(),
            coordinator,
        }
    }

    pub(crate) fn names(&self) -> Vec<&'static str> {
        self.entries.iter().map(|entry| entry.name).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_names_emptiness_and_debug_are_exact() {
        fn build() -> u32 {
            1
        }

        let mut services = Services::new();
        assert!(services.is_empty());
        assert!(services.names().is_empty());

        services
            .register(crate::ServiceDescriptor::generated(
                crate::ServiceIdentity::<u32>::new("svc"),
                crate::ServiceLifetime::Transient,
                crate::ConstructorMode::Sync,
                &[],
                build as fn() -> u32,
            ))
            .unwrap();
        assert!(!services.is_empty());
        assert_eq!(services.names(), ["svc"]);

        let frozen = services.freeze();
        assert!(!frozen.is_empty());
        assert_eq!(frozen.names(), ["svc"]);

        let entry_debug = format!("{:?}", frozen.entries[0]);
        assert!(entry_debug.contains("Entry"), "{entry_debug}");
        assert!(entry_debug.contains("svc"), "{entry_debug}");
    }
}
