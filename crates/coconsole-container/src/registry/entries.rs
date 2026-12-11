//! Frozen registry entry payloads: concrete services and trait bindings.

use crate::ServiceDescriptor;
use crate::binding::generated::GeneratedBinding;
use crate::singleton_slot::SingletonSlot;

use super::traits::ServiceDescriptorMetadata;

pub(crate) type ErasedInstance = SingletonSlot;
pub(crate) type CheckedService<'a, T, I> = (&'a ServiceDescriptor<T, I>, &'a ErasedInstance);

/// Kind of a frozen registry entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum EntryKind {
    /// A concrete service declaration.
    Service,
    /// A generated trait or alias view onto a concrete service.
    Binding,
}

pub(crate) struct Entry {
    pub(crate) name: &'static str,
    pub(crate) payload: EntryPayload,
}

pub(crate) enum EntryPayload {
    Service {
        metadata: Box<dyn ServiceDescriptorMetadata>,
        singleton: Box<ErasedInstance>,
    },
    Binding(Box<BindingEntry>),
}

/// Boxed binding payload so the entry enum stays small.
pub(crate) struct BindingEntry {
    pub(crate) binding: &'static GeneratedBinding,
    pub(crate) resolve: Box<dyn core::any::Any + Send + Sync>,
    pub(crate) resolve_async: Box<dyn core::any::Any + Send + Sync>,
}

impl EntryPayload {
    pub(crate) fn metadata(&self) -> &dyn ServiceDescriptorMetadata {
        match self {
            Self::Service { metadata, .. } => metadata.as_ref(),
            Self::Binding(entry) => entry.binding,
        }
    }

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
