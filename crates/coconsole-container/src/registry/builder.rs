//! Mutable composition: registering declarations and freezing the registry.

use std::collections::HashSet;
use std::sync::OnceLock;

use crate::ServiceDescriptor;
use crate::binding::generated::GeneratedBinding;
use crate::registry::singleton_slot::SingletonSlot;
use crate::registry::wait_edges::Coordinator;

use super::entries::{Entry, EntryPayload};
use super::errors::ServiceRegistrationError;
use super::frozen::FrozenServices;
use super::traits::ServiceDescriptorMetadata as _;

/// Mutable composition of generated service declarations.
#[derive(Default)]
pub struct Services {
    /// Registered entries in registration order.
    pub(crate) entries: Vec<Entry>,
    /// Every registered key, mirroring the entry names exactly. Kept in
    /// step at the only two mutation sites (`push_registered` and the
    /// retain in `replace`) so duplicate checks are hash lookups instead
    /// of a linear scan per candidate name.
    pub(crate) registered_names: HashSet<&'static str>,
    /// Wait-graph coordinator shared by every slot this composition
    /// creates; handed to the frozen registry at freeze.
    pub(crate) coordinator: Coordinator,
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
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            registered_names: HashSet::new(),
            coordinator: Coordinator::new(),
        }
    }

    /// Runs registration and freezes only a valid registry; registration
    /// errors propagate to the caller.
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
                singleton: Box::new(SingletonSlot::new_with_coordinator(
                    self.coordinator.clone(),
                )),
            },
        });
        self.entries
            .extend(bindings.iter().map(GeneratedBinding::entry));
        self.registered_names.insert(name);
        self.registered_names
            .extend(bindings.iter().map(|binding| binding.name));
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
        // First duplicated candidate in declaration order wins: a name
        // already registered, or repeated within this candidate.
        let mut seen: Vec<&'static str> = Vec::new();
        for candidate in core::iter::once(name).chain(bindings.iter().map(|binding| binding.name)) {
            if self.registered_names.contains(candidate) || seen.contains(&candidate) {
                return Err(ServiceRegistrationError::Duplicate { name: candidate });
            }
            seen.push(candidate);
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
        self.registered_names.contains(name)
    }

    /// Explicitly replaces an already registered generated descriptor before freeze.
    ///
    /// The key must name a concrete service (a binding key fails with
    /// [`ServiceRegistrationError::Binding`]; a missing key with
    /// [`ServiceRegistrationError::Missing`]). Checks run against the
    /// registry without the old declaration and before any change, so a
    /// rejected replacement leaves the original untouched; a successful
    /// one swaps the whole declaration (bindings included) with a fresh
    /// singleton cache. Freeze consumes the composition, so replacement
    /// after freeze is not expressible:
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

        // Names owned by the currently registered declaration:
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
            if !old_names.contains(&new_name) && self.registered_names.contains(new_name) {
                return Err(ServiceRegistrationError::Duplicate { name: new_name });
            }
        }

        // Every check passed before this point; only now does the registry
        // change, so a rejected replacement is atomic.
        self.entries
            .retain(|entry| !old_names.contains(&entry.name));
        for old_name in &old_names {
            self.registered_names.remove(old_name);
        }

        self.push_registered(name, service);
        Ok(())
    }

    /// Consumes this composition and seals it as an immutable registry.
    #[must_use]
    #[doc(hidden)]
    pub fn freeze(self) -> FrozenServices {
        FrozenServices {
            entries: self.entries,
            graph_validation: OnceLock::new(),
            graph_cache: OnceLock::new(),
            coordinator: self.coordinator,
        }
    }

    /// Registered service names in registration order.
    pub(crate) fn names(&self) -> Vec<&'static str> {
        self.entries.iter().map(|entry| entry.name).collect()
    }
}
