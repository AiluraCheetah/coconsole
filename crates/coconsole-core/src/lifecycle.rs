//! Lifecycle boundaries for command dispatch.
//!
//! These contracts name the dispatch phases and preserve the distinction
//! between a primary command outcome and secondary finalization failures.
//! They do not schedule or invoke hooks, start a runtime, convert panics to
//! ordinary results, or decide output/finalization ordering.
//!
//! Cancellation is cooperative; this module does not model interruption of
//! blocking code or promise hook execution after abrupt termination.
//! Panics retain natural Rust behavior and are not represented as command
//! errors here. Planned execution (`planned`) decides — without invoking
//! domain work — whether a prepared plan is simulated, needs confirmation,
//! or applies; driving prepare/simulate/apply closures through that
//! decision is the facade's pipeline, not this module's.

/// Dispatch phase boundaries.
///
/// Ordering rules are defined by the runtime contract (before hooks in
/// registration order; after/finally in reverse). This enum names the phases
/// without implementing dispatch.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum LifecyclePhase {
    /// Before hooks run before the handler.
    Before,
    /// The command handler executes.
    Handler,
    /// After hooks observe the handler result.
    After,
    /// Finalization runs cleanup/finally work.
    Finally,
}

mod cancellation;
mod planned;

pub use cancellation::CancellationToken;
pub use planned::{
    Authorization, Plan, PlannedDecision, PlannedOutcome, confirmation_declined,
    confirmation_required, planned_decision,
};

mod context;
mod hooks;

pub use context::ExecutionContext;
pub use hooks::{AsyncHook, HookDeclaration, HookKind, HookMetadata, SyncHook};
