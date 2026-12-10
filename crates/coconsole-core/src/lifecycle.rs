//! Lifecycle boundaries for command dispatch.
//!
//! These contracts name the agreed dispatch phases and preserve the distinction
//! between a primary command outcome and secondary finalization failures.
//! They do not schedule or invoke hooks, start a runtime, convert panics to
//! ordinary results, or decide output/finalization ordering.
//!
//! Scope notes:
//! - Cancellation is cooperative (SPEC-14); this module does not model
//!   interruption of blocking code or promise hook execution after abrupt
//!   termination.
//! - Panics retain natural Rust behavior and are not represented as command
//!   errors here.
//! - Planned execution (`planned`) decides — without invoking domain
//!   work — whether a prepared plan is simulated, needs confirmation,
//!   or applies; driving prepare/simulate/apply closures through that
//!   decision is the facade's pipeline, not this module's.

use core::fmt;

use crate::ApplicationIdentity;
use crate::capability::{Availability, Capability, CapabilityBoundary};
use crate::command::{AsyncInvoker, ExecutionMode, SyncInvoker};
use crate::error::CommandError;
use crate::outcome::CommandOutcome;

/// Agreed dispatch phase boundaries.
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

/// Kind of lifecycle hook declared by an annotated function.
///
/// Before hooks run in registration order; after and finally hooks run in
/// reverse registration order (SPEC-15). Dispatch semantics are owned by the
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
    declared_name: &'a str,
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
    meta: M,
}

impl<M> HookDeclaration<M> {
    /// Wrap static hook metadata.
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
    declaration: HookDeclaration<M>,
    invoker: SyncInvoker<H>,
}

impl<M, H> SyncHook<M, H> {
    /// Create a synchronous hook from declaration metadata and a typed invoker.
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
    declaration: HookDeclaration<M>,
    invoker: AsyncInvoker<H>,
}

impl<M, H> AsyncHook<M, H> {
    /// Create an asynchronous hook from declaration metadata and a typed invoker.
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

mod cancellation;
mod planned;

pub use cancellation::CancellationToken;
pub use planned::{
    Authorization, Plan, PlannedDecision, PlannedOutcome, confirmation_declined,
    confirmation_required, planned_decision,
};

/// Invocation-scoped execution context for one selected command.
///
/// The context is an owned value created for a single invocation and
/// released when that invocation ends. It carries the invocation metadata
/// (application identity and the selected command path), the validated
/// execution mode, a snapshot of capability boundaries, and the dispatch
/// phase the invocation has reached. Internal execution and lifecycle
/// adapters read it through a shared reference; only the dispatcher
/// advances the phase, through `&mut`
/// [`set_phase`](Self::set_phase).
///
/// The context is not a service locator: it holds no registry, no erased
/// values, and no lookup by type or name. Injected services keep resolving
/// through the application's frozen registry, which adapters receive
/// separately. There is no global or thread-local context: concurrent
/// invocations each own a distinct value, so neither can observe or mutate
/// the other's metadata or phase. The cancellation token is the deliberate
/// exception to clone independence: clones of one context share its token
/// so participating work can request and observe the same cancellation,
/// while distinct contexts own distinct tokens.
#[derive(Clone)]
pub struct ExecutionContext {
    identity: ApplicationIdentity,
    command_path: Vec<String>,
    mode: ExecutionMode,
    capabilities: Vec<CapabilityBoundary>,
    phase: LifecyclePhase,
    cancellation: CancellationToken,
}

impl ExecutionContext {
    /// Creates the context for one invocation at its starting phase.
    pub fn new(
        identity: ApplicationIdentity,
        command_path: Vec<String>,
        mode: ExecutionMode,
        capabilities: Vec<CapabilityBoundary>,
        phase: LifecyclePhase,
    ) -> Self {
        Self {
            identity,
            command_path,
            mode,
            capabilities,
            phase,
            cancellation: CancellationToken::new(),
        }
    }

    /// The application identity selected at composition.
    pub fn identity(&self) -> &ApplicationIdentity {
        &self.identity
    }

    /// Canonical subcommand segments selected for this invocation; empty
    /// for a standalone root.
    pub fn command_path(&self) -> &[String] {
        &self.command_path
    }

    /// The execution mode selected for this invocation.
    pub const fn mode(&self) -> ExecutionMode {
        self.mode
    }

    /// The capability boundaries in effect for this invocation.
    pub fn capabilities(&self) -> &[CapabilityBoundary] {
        &self.capabilities
    }

    /// Availability of one capability, when its boundary was supplied.
    ///
    /// When the snapshot repeats a capability, the first boundary wins.
    pub fn capability(&self, capability: Capability) -> Option<Availability> {
        self.capabilities
            .iter()
            .find(|boundary| boundary.capability() == capability)
            .map(CapabilityBoundary::availability)
    }

    /// The dispatch phase this invocation has reached.
    pub const fn phase(&self) -> LifecyclePhase {
        self.phase
    }

    /// Advances the dispatch phase; only the dispatcher calls this.
    ///
    /// Transitions move forward only (`Before` -> `Handler` -> `After` ->
    /// `Finally`) and may skip phases, so a failed before hook can move
    /// straight to `Finally`. Repeating the current phase succeeds;
    /// moving backwards returns `false` and leaves the phase unchanged.
    pub fn set_phase(&mut self, phase: LifecyclePhase) -> bool {
        if phase_rank(phase) >= phase_rank(self.phase) {
            self.phase = phase;
            true
        } else {
            false
        }
    }

    /// The cooperative cancellation token for this invocation.
    ///
    /// The returned clone shares its state with this context's token:
    /// cancelling through any clone is observable through all of them.
    /// Distinct contexts own distinct tokens, so concurrent invocations
    /// cannot cancel each other.
    pub fn cancellation_token(&self) -> CancellationToken {
        self.cancellation.clone()
    }
}

impl PartialEq for ExecutionContext {
    fn eq(&self, other: &Self) -> bool {
        self.identity == other.identity
            && self.command_path == other.command_path
            && self.mode == other.mode
            && self.capabilities == other.capabilities
            && self.phase == other.phase
            && self.cancellation == other.cancellation
    }
}

impl Eq for ExecutionContext {}

impl fmt::Debug for ExecutionContext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ExecutionContext")
            .field("identity", &self.identity)
            .field("command_path", &self.command_path)
            .field("mode", &self.mode)
            .field("capabilities", &self.capabilities)
            .field("phase", &self.phase)
            .field("cancellation", &self.cancellation)
            .finish()
    }
}

fn phase_rank(phase: LifecyclePhase) -> u8 {
    match phase {
        LifecyclePhase::Before => 0,
        LifecyclePhase::Handler => 1,
        LifecyclePhase::After => 2,
        LifecyclePhase::Finally => 3,
    }
}

/// A secondary failure reported during after/finalization work.
///
/// Secondary failures are reported without replacing the primary command
/// outcome. Within one invocation they are held in deterministic
/// execution order: after-hook failures first (reverse registration
/// order), then finally-hook failures (reverse registration order).
#[derive(Debug)]
pub struct SecondaryFailure {
    phase: LifecyclePhase,
    error: CommandError,
}

impl SecondaryFailure {
    /// Records a secondary failure from the given lifecycle phase.
    pub fn new(phase: LifecyclePhase, error: CommandError) -> Self {
        Self { phase, error }
    }

    /// The phase that reported this secondary failure.
    pub fn phase(&self) -> LifecyclePhase {
        self.phase
    }

    /// The reported secondary error.
    pub fn error(&self) -> &CommandError {
        &self.error
    }
}

/// Final command outcome after lifecycle finalization.
///
/// The primary outcome is preserved for observation; secondary finalization
/// failures are reported alongside it without replacing it, in
/// deterministic execution order: after-hook failures first (reverse
/// registration order), then finally-hook failures (reverse registration
/// order).
#[derive(Debug)]
pub struct LifecycleOutcome<V = ()> {
    primary: CommandOutcome<V>,
    secondary: Vec<SecondaryFailure>,
}

impl<V> LifecycleOutcome<V> {
    /// Creates a finalized lifecycle outcome.
    pub fn new(primary: CommandOutcome<V>, secondary: Vec<SecondaryFailure>) -> Self {
        Self { primary, secondary }
    }

    /// The primary command outcome, observable without mutation.
    pub fn primary(&self) -> &CommandOutcome<V> {
        &self.primary
    }

    /// Secondary failures reported without replacing the primary outcome,
    /// in deterministic execution order (after failures, then finally
    /// failures; reverse registration order within each phase).
    pub fn secondary_failures(&self) -> &[SecondaryFailure] {
        &self.secondary
    }

    /// Returns `true` when no secondary failures were reported.
    pub fn has_no_secondary_failures(&self) -> bool {
        self.secondary.is_empty()
    }
}

#[cfg(test)]
mod tests;
