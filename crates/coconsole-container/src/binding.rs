//! Typed views onto an existing singleton; bindings never cache an instance.

use std::{any::Any, cell::Cell, error::Error, fmt, future::Future, pin::Pin, sync::Arc};

use crate::{BindingEntry, Entry, EntryPayload, FrozenServices, ResolveError, ServiceDescriptor};
use std::any::TypeId;

/// Constructor failure with its original error retained behind a trait object.
///
/// Generated binding resolvers capture the error through
/// [`ConstructorFailureValue`]: an error that converts into
/// `Box<dyn Error + Send + Sync>` (including `&'static str` and `String`
/// errors) is stored in that form so it can cross the erased and command
/// boundaries as a source, while any other error that converts into
/// `Box<dyn Error>` is retained as-is. Both forms keep the original
/// error inspectable through [`source`](Error::source) at this level;
/// only the `Send + Sync` form can remain a source after erasure, the
/// rest take the erased error's documented message-only fallback.
pub struct ConstructorFailure(ConstructorFailureInner);

enum ConstructorFailureInner {
    SendSync(Box<dyn Error + Send + Sync>),
    Plain(Box<dyn Error>),
}

impl ConstructorFailure {
    pub(crate) fn from_send_sync(error: Box<dyn Error + Send + Sync>) -> Self {
        Self(ConstructorFailureInner::SendSync(error))
    }

    pub(crate) fn from_plain(error: Box<dyn Error>) -> Self {
        Self(ConstructorFailureInner::Plain(error))
    }

    /// The retained error as a `Send + Sync` box, if it was captured in
    /// that form.
    pub(crate) fn into_send_sync_box(self) -> Option<Box<dyn Error + Send + Sync>> {
        match self.0 {
            ConstructorFailureInner::SendSync(error) => Some(error),
            ConstructorFailureInner::Plain(_) => None,
        }
    }

    fn generic() -> Self {
        Self::from_plain(Box::new(std::io::Error::other(
            "constructor returned an error",
        )))
    }
}

impl fmt::Debug for ConstructorFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            ConstructorFailureInner::SendSync(error) => {
                write!(formatter, "ConstructorFailure({error:?})")
            }
            ConstructorFailureInner::Plain(error) => {
                write!(formatter, "ConstructorFailure({error:?})")
            }
        }
    }
}

impl fmt::Display for ConstructorFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            ConstructorFailureInner::SendSync(error) => error.fmt(formatter),
            ConstructorFailureInner::Plain(error) => error.fmt(formatter),
        }
    }
}

impl Error for ConstructorFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.0 {
            ConstructorFailureInner::SendSync(error) => {
                Some(error.as_ref() as &(dyn Error + 'static))
            }
            ConstructorFailureInner::Plain(error) => Some(error.as_ref() as &(dyn Error + 'static)),
        }
    }
}

/// A constructor error awaiting capture as a [`ConstructorFailure`].
///
/// Generated binding resolvers wrap the concrete error in this value at
/// a concrete call site and call `capture_constructor_failure`.
/// Resolution selects the strongest available capture: the by-value
/// [`CaptureConstructorFailure`] method stores errors that convert into
/// `Box<dyn Error + Send + Sync>` in that form, and the inherent method
/// below stores any other error that converts into `Box<dyn Error>`
/// as-is, so trait bindings keep accepting every error type they
/// accepted before. Errors converting into neither form do not compile
/// at the binding declaration, as before.
#[doc(hidden)]
pub struct ConstructorFailureValue<E>(Cell<Option<E>>);

impl<E> ConstructorFailureValue<E> {
    /// Wraps a constructor error for capture as a [`ConstructorFailure`].
    #[doc(hidden)]
    pub fn new(error: E) -> Self {
        Self(Cell::new(Some(error)))
    }
}

impl<E: Into<Box<dyn Error>>> ConstructorFailureValue<E> {
    /// Captures the wrapped error as a plain boxed standard error.
    #[doc(hidden)]
    pub fn capture_constructor_failure(&self) -> ConstructorFailure {
        match self.0.take() {
            Some(error) => ConstructorFailure::from_plain(error.into()),
            None => ConstructorFailure::generic(),
        }
    }
}

/// Captures a constructor error that converts into
/// `Box<dyn Error + Send + Sync>` as a [`ConstructorFailure`].
#[doc(hidden)]
pub trait CaptureConstructorFailure {
    /// Captures the wrapped error, preserving its `Send + Sync` form.
    fn capture_constructor_failure(self) -> ConstructorFailure;
}

impl<E: Into<Box<dyn Error + Send + Sync>>> CaptureConstructorFailure
    for ConstructorFailureValue<E>
{
    fn capture_constructor_failure(self) -> ConstructorFailure {
        match self.0.into_inner() {
            Some(error) => ConstructorFailure::from_send_sync(error.into()),
            None => ConstructorFailure::generic(),
        }
    }
}

/// Trait bindings share the same error variants as concrete resolutions.
pub type TraitResolveError = ResolveError<ConstructorFailure>;

pub(crate) type ResolveBinding<T> = fn(&FrozenServices) -> Result<Arc<T>, TraitResolveError>;

type AsyncResolveBinding<T> =
    for<'a> fn(
        &'a FrozenServices,
    ) -> Pin<Box<dyn Future<Output = Result<Arc<T>, TraitResolveError>> + Send + 'a>>;

#[doc(hidden)]
pub fn erase_binding_none() -> Box<dyn Any + Send + Sync> {
    Box::new(()) as Box<dyn Any + Send + Sync>
}

#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct GeneratedBinding {
    pub(crate) name: &'static str,
    pub(crate) target: &'static str,
    pub(crate) type_id: TypeId,
    mode: crate::ConstructorMode,
    erase: fn() -> Box<dyn Any + Send + Sync>,
    erase_async: fn() -> Box<dyn Any + Send + Sync>,
}

impl GeneratedBinding {
    pub(crate) fn entry(binding: &'static Self) -> Entry {
        Entry {
            name: binding.name,
            payload: EntryPayload::Binding(Box::new(BindingEntry {
                binding,
                resolve: (binding.erase)(),
                resolve_async: (binding.erase_async)(),
            })),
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
        mode: crate::ConstructorMode::Sync,
        erase,
        erase_async: erase_binding_none,
    }
}

/// ABI for generated registrations carrying both resolution modes; not a
/// user-defined factory protocol.
#[doc(hidden)]
pub const fn generated_binding_with_async(
    name: &'static str,
    target: &'static str,
    type_id: TypeId,
    mode: crate::ConstructorMode,
    erase: fn() -> Box<dyn Any + Send + Sync>,
    erase_async: fn() -> Box<dyn Any + Send + Sync>,
) -> GeneratedBinding {
    GeneratedBinding {
        name,
        target,
        type_id,
        mode,
        erase,
        erase_async,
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
        self.mode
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

/// Stores the macro's typed resolver, not an instance of the service.
#[doc(hidden)]
pub fn erase_binding<T: ?Sized + 'static>(
    resolve: ResolveBinding<T>,
) -> Box<dyn Any + Send + Sync> {
    Box::new(resolve) as Box<dyn core::any::Any + Send + Sync>
}

/// Stores the macro's typed asynchronous resolver, not an instance.
#[doc(hidden)]
pub fn erase_binding_async<T: ?Sized + 'static>(
    resolve: AsyncResolveBinding<T>,
) -> Box<dyn Any + Send + Sync> {
    Box::new(resolve) as Box<dyn core::any::Any + Send + Sync>
}

impl<T: ?Sized, I> ServiceDescriptor<T, I> {
    /// Attaches only the views emitted by the singleton declaration.
    #[doc(hidden)]
    pub const fn with_generated_bindings(mut self, bindings: &'static [GeneratedBinding]) -> Self {
        self.bindings = bindings;
        self
    }
}

impl FrozenServices {
    /// Resolves a declared trait key without naming the implementation or constructor.
    pub fn resolve_singleton_trait<T: ?Sized + 'static>(
        &self,
        name: &'static str,
    ) -> Result<Arc<T>, TraitResolveError> {
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let EntryPayload::Binding(entry) = self.lookup(name)? else {
            return Err(ResolveError::TypeMismatch { name });
        };
        let resolve = entry
            .resolve
            .downcast_ref::<ResolveBinding<T>>()
            .ok_or(ResolveError::TypeMismatch { name })?;
        resolve(self)
    }

    /// Resolves a declared trait key asynchronously without naming the
    /// implementation or constructor.
    ///
    /// Dispatch is by the resolver the binding registered, not by the
    /// trait object's written bounds: generated bindings register an
    /// async resolver and poll it here, so waiters park on a waker
    /// instead of blocking the polling thread. That covers trait
    /// objects whose `Send + Sync` capability is inherited from
    /// supertraits as well as written `dyn Trait + Send + Sync`. A
    /// binding without an async resolver (a synchronous constructor
    /// under a plain `dyn Trait`) runs its sync resolver inline on the
    /// polling thread and may block it; no async lease is taken for
    /// that fallback. The synchronous trait API is unchanged.
    pub async fn resolve_singleton_trait_async<T: ?Sized + 'static>(
        &self,
        name: &'static str,
    ) -> Result<Arc<T>, TraitResolveError> {
        self.validate()
            .map_err(|error| ResolveError::Graph { error })?;
        let EntryPayload::Binding(entry) = self.lookup(name)? else {
            return Err(ResolveError::TypeMismatch { name });
        };
        if let Some(resolve_async) = entry.resolve_async.downcast_ref::<AsyncResolveBinding<T>>() {
            return resolve_async(self).await;
        }
        let resolve = entry
            .resolve
            .downcast_ref::<ResolveBinding<T>>()
            .ok_or(ResolveError::TypeMismatch { name })?;
        // Manual sync bindings have no async resolver: run theirs directly.
        // Generated bindings always register one and never reach here.
        resolve(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ServiceDescriptorMetadata as _;

    #[test]
    fn constructor_failure_preserves_message_source_and_send_sync_form() {
        let send_sync = ConstructorFailure::from_send_sync(Box::new(std::io::Error::other("boom")));
        assert_eq!(format!("{send_sync}"), "boom");
        let debug = format!("{send_sync:?}");
        assert!(debug.contains("ConstructorFailure"), "{debug}");
        assert!(debug.contains("boom"), "{debug}");
        let source = <ConstructorFailure as std::error::Error>::source(&send_sync)
            .expect("send-sync source retained");
        assert_eq!(format!("{source}"), "boom");
        let boxed = send_sync
            .into_send_sync_box()
            .expect("send-sync form converts");
        assert_eq!(boxed.to_string(), "boom");

        let plain = ConstructorFailure::from_plain(Box::new(std::io::Error::other("plain")));
        assert_eq!(format!("{plain}"), "plain");
        let source = <ConstructorFailure as std::error::Error>::source(&plain)
            .expect("plain source retained");
        assert_eq!(format!("{source}"), "plain");
        assert!(plain.into_send_sync_box().is_none());
    }

    #[test]
    fn generated_binding_reports_generated_metadata() {
        let binding = generated_binding("reader", "svc", TypeId::of::<u32>(), erase_binding_none);
        assert!(binding.generated());
        assert!(binding.dependencies().is_empty());
        assert!(binding.bindings().is_empty());
        assert_eq!(binding.binding_target(), Some("svc"));
        assert_eq!(
            crate::ServiceDescriptorMetadata::type_id(&binding),
            TypeId::of::<u32>()
        );
        assert!(!binding.supports_erased_invoker());
        assert!(!binding.supports_erased_async_invoker());
    }
}
