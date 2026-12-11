//! Frozen registry entry payloads: concrete services and trait bindings.

use crate::ServiceDescriptor;
use crate::binding::generated::GeneratedBinding;
use crate::singleton_slot::SingletonSlot;

use super::traits::ServiceDescriptorMetadata;

/// Singleton cache slot erased behind a frozen entry payload.
pub(crate) type ErasedInstance = SingletonSlot;
/// Descriptor and cache-slot pair returned by checked lookup.
pub(crate) type CheckedService<'a, T, I> = (&'a ServiceDescriptor<T, I>, &'a ErasedInstance);

/// Kind of a frozen registry entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum EntryKind {
    /// A concrete service declaration.
    Service,
    /// A generated trait or alias view onto a concrete service.
    Binding,
}

/// One frozen registry entry.
pub(crate) struct Entry {
    /// Declared service name.
    pub(crate) name: &'static str,
    /// Concrete-service or trait-binding payload.
    pub(crate) payload: EntryPayload,
}

/// Frozen payload: a concrete service or a trait binding view onto one.
pub(crate) enum EntryPayload {
    /// Concrete service: its descriptor metadata and singleton cache.
    Service {
        /// Erased descriptor metadata.
        metadata: Box<dyn ServiceDescriptorMetadata>,
        /// Singleton cache slot for the service.
        singleton: Box<ErasedInstance>,
    },
    /// Generated trait binding: boxed so the enum stays small.
    Binding(Box<BindingEntry>),
}

/// Boxed binding payload so the entry enum stays small.
pub(crate) struct BindingEntry {
    /// The generated binding declaration this entry came from.
    pub(crate) binding: &'static GeneratedBinding,
    /// Boxed sync resolver (`ResolveBinding<T>`).
    pub(crate) resolve: Box<dyn core::any::Any + Send + Sync>,
    /// Boxed async resolver (`AsyncResolveBinding<T>`), if generated.
    pub(crate) resolve_async: Box<dyn core::any::Any + Send + Sync>,
}

impl EntryPayload {
    /// Metadata view of the payload, concrete or binding.
    pub(crate) fn metadata(&self) -> &dyn ServiceDescriptorMetadata {
        match self {
            Self::Service { metadata, .. } => metadata.as_ref(),
            Self::Binding(entry) => entry.binding,
        }
    }

    /// Cache slot for concrete services; bindings have none.
    pub(crate) fn service(&self) -> Option<&ErasedInstance> {
        match self {
            Self::Service { singleton, .. } => Some(singleton),
            Self::Binding { .. } => None,
        }
    }
}

impl core::fmt::Debug for Entry {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("Entry")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}
