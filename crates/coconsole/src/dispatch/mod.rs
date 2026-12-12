//! Leaf invocation dispatch shared by the root and nested executors.
//!
//! The dispatcher owns the invocation context phase: before hooks run in
//! registration order, the phase advances to `Handler` only after every
//! before hook succeeds, and to `After` once the handler outcome exists.
//! After hooks then run in reverse registration order at the `After`
//! boundary, observing the invocation without replacing the primary
//! outcome. Finally hooks close every initiated invocation: once dispatch
//! is entered for a selected handler, they run in reverse registration
//! order at the `Finally` boundary on success and on every failure path.
//! A failed phase advance before the handler runs is the primary
//! failure; a failed advance once the handler outcome exists is a
//! secondary failure in execution order and never replaces that outcome.
//! Finally hooks still run on both paths.
//! Hook adapters receive the frozen service registry and a clone of the
//! invocation's cancellation token; the context itself is never passed to
//! them. Dispatch observes cancellation cooperatively at entry and again
//! before the handler: an already-cancelled invocation runs no before
//! hooks or handler, still finalizes, and fails with
//! `invocation cancelled`. Work that observes cancellation while running
//! returns its own error; nothing is forcibly interrupted.

use crate::core_contracts::lifecycle::ExecutionContext;
use coconsole_container::FrozenServices;

use crate::{
    HookSet,
    execution::{AsyncAdapter, GlobalFlags, SyncAdapter},
    output::OutputMode,
    parser::Invocation,
};

/// Primary dispatch outcome with secondary failures in execution order:
/// after-hook failures first, then finally-hook failures. Secondaries
/// never replace the primary outcome.
pub(crate) type DispatchOutcome = (
    Result<crate::execution::SyncOutcome, crate::core_contracts::error::CommandError>,
    Vec<crate::core_contracts::outcome::SecondaryFailure>,
);

/// Inputs for invoking the selected leaf on the synchronous path.
///
/// Each execution path receives only the inputs it uses: the sync
/// inputs carry no async adapter, so supplying one to this path is
/// impossible by construction instead of being silently dropped. Grouping
/// the context, invocation, bound-input source, frozen registry, validated
/// hook set, and generated adapter into named fields keeps each dispatch
/// call site readable as lifecycle consumers join them. The context is the
/// only mutable input, and only the dispatcher advances its phase.
pub(crate) struct SyncDispatch<'a> {
    pub(crate) context: &'a mut ExecutionContext,
    pub(crate) input: &'a Invocation,
    pub(crate) globals: Option<&'a GlobalFlags>,
    pub(crate) services: Option<&'a FrozenServices>,
    pub(crate) hooks: Option<&'a HookSet>,
    pub(crate) sync_adapter: Option<SyncAdapter>,
    /// Precomputed named rejection used when the
    /// sync path has no adapter for the selected leaf (application tree
    /// path only; `None` keeps the generic dispatch message).
    pub(crate) mode_rejection: Option<String>,
    /// Resolved output mode for this invocation: computed by
    /// the executor from command/per-call/global layers before
    /// dispatch, never mutated here. The adapter guard and the
    /// feature-off rejection read it; rendering receives the same
    /// resolved value back from the executor.
    pub(crate) output_mode: OutputMode,
}

/// Inputs for invoking the selected leaf on the asynchronous path.
///
/// The async path may run either adapter kind — an async adapter is polled
/// through the caller's executor and a sync-only leaf runs inline — so both
/// adapters belong here. It carries no `mode_rejection`: that named sync
/// rejection is never consulted on this path, so it cannot be supplied —
/// and silently dropped — here.
pub(crate) struct AsyncDispatch<'a> {
    pub(crate) context: &'a mut ExecutionContext,
    pub(crate) input: &'a Invocation,
    pub(crate) globals: Option<&'a GlobalFlags>,
    pub(crate) services: Option<&'a FrozenServices>,
    pub(crate) hooks: Option<&'a HookSet>,
    pub(crate) sync_adapter: Option<SyncAdapter>,
    pub(crate) async_adapter: Option<AsyncAdapter>,
    /// Resolved output mode for this invocation (see
    /// [`SyncDispatch::output_mode`]).
    pub(crate) output_mode: OutputMode,
}

mod r#async;
mod hooks;
mod lifecycle;
mod sync;

pub(crate) use r#async::invoke_async;
pub(crate) use sync::invoke;
#[cfg(test)]
mod tests;
