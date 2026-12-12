//! Explicit lifecycle hook registration, separate from dispatch.
//!
//! The `#[before]`, `#[after]`, and `#[finally]` attributes emit one
//! [`HookDescriptor`] companion per annotated function. The generated
//! adapter carries the function itself, resolved from the frozen service
//! registry only (see [`SyncHookAdapter`]). Registering those companions
//! through [`Hooks`] preserves registration order in a validated
//! [`HookSet`], which applications supply through
//! [`Application::hooks`](crate::Application::hooks). Before hooks are
//! dispatched in registration order before the handler; after hooks
//! are dispatched in reverse registration order once the handler outcome
//! exists; finally hooks run in reverse registration order on
//! every initiated lifecycle path.

use core::fmt;
use std::future::Future;
use std::pin::Pin;

use crate::core_contracts::command::ExecutionMode;
use crate::core_contracts::error::CommandError;
use crate::core_contracts::lifecycle::{CancellationToken, HookKind, HookMetadata};
use coconsole_container::FrozenServices;

/// Generated callback for a synchronous lifecycle hook.
///
/// The first argument is the application's frozen registry, present only when
/// the application supplied one; generated adapters resolve injected
/// parameters from it before the hook runs. An execution context is
/// deliberately not passed: it stays dispatcher-owned (dispatch advances its
/// phase around the hooks). The second argument is the invocation's
/// cooperative cancellation token, handed to hooks that declare
/// `#[cancellation]`.
#[doc(hidden)]
pub type SyncHookAdapter =
    fn(Option<&FrozenServices>, CancellationToken) -> Result<(), CommandError>;

/// Generated callback for an asynchronous lifecycle hook.
///
/// The returned future borrows the frozen registry for the call's duration.
/// Polling it is the caller's executor job: this framework never polls it
/// implicitly, starts no runtime, and calls no `block_on`.
#[doc(hidden)]
pub type AsyncHookAdapter =
    for<'a> fn(
        Option<&'a FrozenServices>,
        CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<(), CommandError>> + Send + 'a>>;

/// Opaque companion emitted by a lifecycle hook attribute.
///
/// Its fields are not available to consumer code.
///
/// ```compile_fail,E0451
/// use coconsole::__internal::{ExecutionMode, HookDescriptor, HookMetadata};
///
/// fn read(_: &()) -> HookMetadata<'static> { unreachable!() }
/// let _ = HookDescriptor { declaration: (), read_metadata: read, sync_adapter: None, async_adapter: None, mode: ExecutionMode::Sync };
/// ```
#[doc(hidden)]
pub struct HookDescriptor<D> {
    declaration: D,
    read_metadata: fn(&D) -> HookMetadata<'static>,
    sync_adapter: Option<SyncHookAdapter>,
    async_adapter: Option<AsyncHookAdapter>,
    mode: ExecutionMode,
}

impl<D> HookDescriptor<D> {
    pub(crate) fn sync_adapter(&self) -> Option<SyncHookAdapter> {
        self.sync_adapter
    }

    pub(crate) fn async_adapter(&self) -> Option<AsyncHookAdapter> {
        self.async_adapter
    }

    pub(crate) fn metadata(&self) -> HookMetadata<'static> {
        (self.read_metadata)(&self.declaration)
    }

    /// The execution mode represented by the annotated hook function.
    pub const fn execution_mode(&self) -> ExecutionMode {
        self.mode
    }
}

impl<D> core::ops::Deref for HookDescriptor<D> {
    type Target = D;

    fn deref(&self) -> &D {
        &self.declaration
    }
}

/// Constructor for macro expansions; not a supported manual registration API.
#[doc(hidden)]
pub const fn generated_hook<D>(
    declaration: D,
    read_metadata: fn(&D) -> HookMetadata<'static>,
    sync_adapter: Option<SyncHookAdapter>,
    async_adapter: Option<AsyncHookAdapter>,
    mode: ExecutionMode,
) -> HookDescriptor<D> {
    HookDescriptor {
        declaration,
        read_metadata,
        sync_adapter,
        async_adapter,
        mode,
    }
}

/// One registered hook's erased metadata and generated adapter, in
/// registration order. Equality is intentionally not derived: function
/// pointer identity is not meaningful across codegen units.
#[derive(Clone, Debug)]
pub struct HookEntry {
    declared_name: &'static str,
    kind: HookKind,
    mode: ExecutionMode,
    sync_adapter: Option<SyncHookAdapter>,
    async_adapter: Option<AsyncHookAdapter>,
}

impl HookEntry {
    /// The Rust name of the annotated hook function.
    pub const fn declared_name(&self) -> &'static str {
        self.declared_name
    }

    /// The lifecycle kind declared for this hook.
    pub const fn kind(&self) -> HookKind {
        self.kind
    }

    /// The execution mode of the annotated hook function.
    pub const fn mode(&self) -> ExecutionMode {
        self.mode
    }

    /// The generated sync adapter, present exactly on sync hooks.
    pub const fn sync_adapter(&self) -> Option<SyncHookAdapter> {
        self.sync_adapter
    }

    /// The generated async adapter, present exactly on async hooks.
    pub const fn async_adapter(&self) -> Option<AsyncHookAdapter> {
        self.async_adapter
    }
}

/// Collects hook declarations explicitly during application composition.
#[derive(Debug, Default)]
pub struct Hooks {
    entries: Vec<HookEntry>,
}

impl crate::compose::Composable for Hooks {
    type Output = HookSet;
    type Error = HookRegistrationError;

    fn empty() -> Self {
        Self::default()
    }

    fn validate(&self) -> Result<(), HookRegistrationError> {
        self.validate()
    }

    fn into_output(self) -> HookSet {
        HookSet {
            entries: self.entries,
        }
    }
}

impl Hooks {
    /// Runs an explicit registration function and publishes only a valid set.
    #[doc(hidden)]
    pub fn compose(register: impl FnOnce(&mut Self)) -> Result<HookSet, HookRegistrationError> {
        crate::compose::compose_registry(register)
    }

    /// Includes the companion declaration emitted by a hook attribute.
    ///
    /// An ordinary function is not a registration descriptor:
    ///
    /// ```compile_fail
    /// use coconsole::Hooks;
    ///
    /// fn raw_hook() -> Result<(), coconsole::CommandError> { Ok(()) }
    /// let _ = Hooks::compose(|hooks| hooks.register(raw_hook));
    /// ```
    #[doc(hidden)]
    pub fn register<D>(&mut self, descriptor: HookDescriptor<D>) {
        let metadata = descriptor.metadata();
        self.entries.push(HookEntry {
            declared_name: metadata.declared_name(),
            kind: metadata.kind(),
            mode: descriptor.execution_mode(),
            sync_adapter: descriptor.sync_adapter(),
            async_adapter: descriptor.async_adapter(),
        });
    }

    fn validate(&self) -> Result<(), HookRegistrationError> {
        for (index, entry) in self.entries.iter().enumerate() {
            if self.entries[..index].iter().any(|earlier| {
                earlier.kind == entry.kind && earlier.declared_name == entry.declared_name
            }) {
                return Err(HookRegistrationError::DuplicateRegistration {
                    kind: entry.kind,
                    name: entry.declared_name,
                });
            }
        }
        Ok(())
    }
}

/// A validated set of lifecycle hooks in explicit registration order.
#[derive(Debug)]
pub struct HookSet {
    entries: Vec<HookEntry>,
}

impl HookSet {
    /// Registered hooks in registration order.
    pub fn entries(&self) -> &[HookEntry] {
        &self.entries
    }

    /// Number of registered hooks.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no hooks were registered.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Hooks of one kind, preserving registration order.
    pub fn for_kind(&self, kind: HookKind) -> impl Iterator<Item = &HookEntry> + '_ {
        self.entries.iter().filter(move |entry| entry.kind == kind)
    }

    /// Derives the synchronous subset of this set
    /// by dropping every async-mode entry, so one registration can feed
    /// both the synchronous and asynchronous entry points. Asynchronous
    /// after/finally hooks would never run on the sync path anyway;
    /// asynchronous before hooks are dropped here instead of rejected
    /// at dispatch. The generated sync builder does not use this
    /// conversion: async hooks reach sync dispatch, where before hooks
    /// are rejected by name and secondary hooks are skipped by the
    /// runner contract.
    #[doc(hidden)]
    pub fn sync_only(self) -> Self {
        // The semantic for dropped asynchronous before hooks is decided in the DX4 issue.
        HookSet {
            entries: self
                .entries
                .into_iter()
                .filter(|entry| entry.mode() == ExecutionMode::Sync)
                .collect(),
        }
    }
}

/// Invalid hook registrations prevented the hook set from being published.
#[derive(Debug, PartialEq, Eq)]
pub enum HookRegistrationError {
    /// Two declarations claimed the same hook kind and declared name.
    DuplicateRegistration {
        /// The disputed lifecycle kind.
        kind: HookKind,
        /// The disputed Rust function name.
        name: &'static str,
    },
}

fn kind_name(kind: HookKind) -> &'static str {
    match kind {
        HookKind::Before => "before",
        HookKind::After => "after",
        HookKind::Finally => "finally",
    }
}

impl fmt::Display for HookRegistrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateRegistration { kind, name } => write!(
                f,
                "duplicate lifecycle hook registration: {} hook '{name}' is already registered",
                kind_name(*kind),
            ),
        }
    }
}

impl std::error::Error for HookRegistrationError {}
