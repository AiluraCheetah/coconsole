//! Lifecycle hook contract types: metadata, declaration, and the
//! synchronous/asynchronous hook contracts.

use crate::command::{AsyncInvoker, ExecutionMode, SyncInvoker};

use super::context::LifecyclePhase;

/// Kind of lifecycle hook declared by an annotated function.
///
/// Before hooks run in registration order; after and finally hooks run in
/// reverse registration order. Dispatch semantics are owned by the
/// runtime integration, not by this descriptor contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum HookKind {
    /// Runs before the handler; a failure prevents handler invocation.
    Before,
    /// Observes the handler result without replacing or mutating it.
    After,
    /// Finalizes initiated hooks on every initiated lifecycle path.
    Finally,
}

impl core::fmt::Display for HookKind {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(match self {
            Self::Before => "before",
            Self::After => "after",
            Self::Finally => "finally",
        })
    }
}

impl HookKind {
    /// The dispatch phase this hook kind belongs to.
    pub const fn phase(self) -> LifecyclePhase {
        match self {
            Self::Before => LifecyclePhase::Before,
            Self::After => LifecyclePhase::After,
            Self::Finally => LifecyclePhase::Finally,
        }
    }
}

/// Static metadata generated for one annotated hook function.
///
/// The declared name is the Rust function name; registration order is not
/// stored here because the registry preserves the order in which descriptors
/// are registered. The execution mode is carried by [`SyncHook`] /
/// [`AsyncHook`], mirroring the command contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct HookMetadata<'a> {
    /// The Rust name of the annotated hook function.
    declared_name: &'a str,
    /// The lifecycle kind declared for this hook.
    kind: HookKind,
}

impl<'a> HookMetadata<'a> {
    /// Creates hook metadata from the declared function name and kind.
    pub const fn new(declared_name: &'a str, kind: HookKind) -> Self {
        Self {
            declared_name,
            kind,
        }
    }

    /// The Rust name of the annotated hook function.
    pub const fn declared_name(&self) -> &'a str {
        self.declared_name
    }

    /// The lifecycle kind declared for this hook.
    pub const fn kind(&self) -> HookKind {
        self.kind
    }
}

/// Static declaration information for a hook.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HookDeclaration<M> {
    /// The author-declared metadata payload.
    meta: M,
}

impl<M> HookDeclaration<M> {
    /// Wraps static hook metadata.
    pub const fn new(meta: M) -> Self {
        Self { meta }
    }

    /// The preserved declaration metadata.
    pub const fn meta(&self) -> &M {
        &self.meta
    }
}

/// A synchronous hook contract: static declaration plus typed invoker.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyncHook<M, H> {
    /// The hook declaration (metadata).
    declaration: HookDeclaration<M>,
    /// The synchronous invoker for the hook.
    invoker: SyncInvoker<H>,
}

impl<M, H> SyncHook<M, H> {
    /// Creates a synchronous hook from declaration metadata and a typed invoker.
    pub const fn new(declaration: HookDeclaration<M>, invoker: SyncInvoker<H>) -> Self {
        Self {
            declaration,
            invoker,
        }
    }

    /// The static declaration information.
    pub const fn declaration(&self) -> &HookDeclaration<M> {
        &self.declaration
    }

    /// The typed synchronous invoker.
    pub const fn invoker(&self) -> &SyncInvoker<H> {
        &self.invoker
    }

    /// The execution mode represented by this hook contract.
    pub const fn execution_mode(&self) -> ExecutionMode {
        ExecutionMode::Sync
    }
}

/// An asynchronous hook contract: static declaration plus typed invoker.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AsyncHook<M, H> {
    /// The hook declaration (metadata).
    declaration: HookDeclaration<M>,
    /// The asynchronous invoker for the hook.
    invoker: AsyncInvoker<H>,
}

impl<M, H> AsyncHook<M, H> {
    /// Creates an asynchronous hook from declaration metadata and a typed invoker.
    pub const fn new(declaration: HookDeclaration<M>, invoker: AsyncInvoker<H>) -> Self {
        Self {
            declaration,
            invoker,
        }
    }

    /// The static declaration information.
    pub const fn declaration(&self) -> &HookDeclaration<M> {
        &self.declaration
    }

    /// The typed asynchronous invoker.
    pub const fn invoker(&self) -> &AsyncInvoker<H> {
        &self.invoker
    }

    /// The execution mode represented by this hook contract.
    pub const fn execution_mode(&self) -> ExecutionMode {
        ExecutionMode::Async
    }
}
