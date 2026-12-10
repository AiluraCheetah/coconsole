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

pub use cancellation::CancellationToken;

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
mod tests {
    use super::{
        CancellationToken, ExecutionContext, HookKind, LifecycleOutcome, LifecyclePhase,
        SecondaryFailure,
    };
    use crate::ApplicationIdentity;
    use crate::capability::{Availability, Capability, CapabilityBoundary};
    use crate::command::ExecutionMode;
    use crate::error::{CommandError, CommandErrorKind};
    use crate::outcome::CommandOutcome;

    fn make_context(name: &str, path: &[&str], mode: ExecutionMode) -> ExecutionContext {
        ExecutionContext::new(
            ApplicationIdentity::new(name),
            path.iter().map(|segment| (*segment).to_owned()).collect(),
            mode,
            vec![
                CapabilityBoundary::new(Capability::Async, mode.async_availability()),
                CapabilityBoundary::new(Capability::Json, Availability::Reserved),
            ],
            LifecyclePhase::Before,
        )
    }

    #[test]
    fn preserves_primary_success_when_cleanup_reports_secondary_failure() {
        let primary = CommandOutcome::Success(String::from("ok"));
        let secondary = vec![SecondaryFailure::new(
            LifecyclePhase::Finally,
            CommandError::general("cleanup failed"),
        )];

        let outcome = LifecycleOutcome::new(primary, secondary);

        assert!(matches!(
            outcome.primary(),
            CommandOutcome::Success(value) if value == "ok"
        ));
        assert_eq!(outcome.secondary_failures().len(), 1);
        assert_eq!(
            outcome.secondary_failures()[0].phase(),
            LifecyclePhase::Finally
        );
        assert_eq!(
            outcome.secondary_failures()[0].error().kind(),
            CommandErrorKind::GeneralFailure
        );
    }

    #[test]
    fn preserves_primary_failure_when_finalization_also_fails() {
        let primary = CommandOutcome::<()>::Failure(CommandError::general("handler failed"));
        let secondary = vec![
            SecondaryFailure::new(
                LifecyclePhase::After,
                CommandError::general("after hook failed"),
            ),
            SecondaryFailure::new(
                LifecyclePhase::Finally,
                CommandError::general("finally hook failed"),
            ),
        ];

        let outcome = LifecycleOutcome::new(primary, secondary);

        assert_eq!(
            outcome.primary().failure_kind(),
            Some(CommandErrorKind::GeneralFailure)
        );
        assert_eq!(
            outcome.primary().failure().map(CommandError::message),
            Some("handler failed")
        );
        assert_eq!(outcome.secondary_failures().len(), 2);
        assert_eq!(
            outcome.secondary_failures()[0].error().message(),
            "after hook failed"
        );
        assert_eq!(
            outcome.secondary_failures()[1].error().message(),
            "finally hook failed"
        );
    }

    #[test]
    fn represents_before_hook_failure_as_primary_without_handler_result() {
        // A before-hook failure prevents handler invocation; initiated hooks may
        // still be finalized and report secondary failures.
        let primary = CommandOutcome::<()>::Failure(CommandError::invalid_usage("bad input"));
        let secondary = vec![SecondaryFailure::new(
            LifecyclePhase::Finally,
            CommandError::general("cleanup failed"),
        )];

        let outcome = LifecycleOutcome::new(primary, secondary);

        assert_eq!(
            outcome.primary().failure_kind(),
            Some(CommandErrorKind::InvalidUsage)
        );
        assert!(!outcome.has_no_secondary_failures());
        assert_eq!(
            outcome.secondary_failures()[0].phase(),
            LifecyclePhase::Finally
        );
    }

    #[test]
    fn observes_primary_result_without_mutation() {
        let outcome =
            LifecycleOutcome::new(CommandOutcome::Success(String::from("value")), Vec::new());

        let observed: &CommandOutcome<String> = outcome.primary();
        let observed_again: &CommandOutcome<String> = outcome.primary();

        assert!(matches!(observed, CommandOutcome::Success(value) if value == "value"));
        assert!(matches!(observed_again, CommandOutcome::Success(value) if value == "value"));
        assert!(outcome.has_no_secondary_failures());
    }

    #[test]
    fn context_carries_invocation_metadata_and_capabilities() {
        let context = make_context("tool", &["project", "build"], ExecutionMode::Async);

        assert_eq!(context.identity().name(), "tool");
        assert_eq!(context.command_path(), ["project", "build"]);
        assert_eq!(context.mode(), ExecutionMode::Async);
        assert_eq!(context.phase(), LifecyclePhase::Before);
        assert_eq!(context.capabilities().len(), 2);
        assert_eq!(
            context.capability(Capability::Async),
            Some(Availability::Available)
        );
        assert_eq!(
            context.capability(Capability::Json),
            Some(Availability::Reserved)
        );
        assert_eq!(context.capability(Capability::Configuration), None);
    }

    #[test]
    fn context_phase_transitions_forward_only_and_skip_failed_phases() {
        let mut context = make_context("tool", &[], ExecutionMode::Sync);

        assert!(context.set_phase(LifecyclePhase::Handler));
        assert!(context.set_phase(LifecyclePhase::Handler));
        assert!(context.set_phase(LifecyclePhase::After));
        assert!(context.set_phase(LifecyclePhase::Finally));
        assert!(!context.set_phase(LifecyclePhase::Before));
        assert_eq!(context.phase(), LifecyclePhase::Finally);

        let mut failed_before = make_context("tool", &[], ExecutionMode::Sync);
        assert!(failed_before.set_phase(LifecyclePhase::Finally));
        assert_eq!(failed_before.phase(), LifecyclePhase::Finally);
    }

    #[test]
    fn concurrent_contexts_cannot_observe_or_mutate_each_other() {
        let mut first = make_context("one", &["build"], ExecutionMode::Sync);
        let mut second = make_context("two", &["test", "unit"], ExecutionMode::Async);

        assert!(first.set_phase(LifecyclePhase::Finally));

        assert_eq!(first.identity().name(), "one");
        assert_eq!(first.command_path(), ["build"]);
        assert_eq!(first.mode(), ExecutionMode::Sync);
        assert_eq!(first.phase(), LifecyclePhase::Finally);
        assert_eq!(
            first.capability(Capability::Async),
            Some(Availability::Unavailable)
        );

        assert_eq!(second.identity().name(), "two");
        assert_eq!(second.command_path(), ["test", "unit"]);
        assert_eq!(second.mode(), ExecutionMode::Async);
        assert_eq!(second.phase(), LifecyclePhase::Before);
        assert_eq!(
            second.capability(Capability::Async),
            Some(Availability::Available)
        );

        assert!(second.set_phase(LifecyclePhase::Handler));
        assert_eq!(first.phase(), LifecyclePhase::Finally);
    }

    #[test]
    fn contexts_on_separate_threads_stay_isolated() {
        let handles: Vec<_> = (0..4)
            .map(|index| {
                std::thread::spawn(move || {
                    let mode = if index % 2 == 0 {
                        ExecutionMode::Sync
                    } else {
                        ExecutionMode::Async
                    };
                    let mut context = make_context(&format!("app-{index}"), &["leaf"], mode);
                    assert!(context.set_phase(LifecyclePhase::Handler));
                    assert!(context.set_phase(LifecyclePhase::Finally));
                    (
                        context.identity().name().to_owned(),
                        context.mode(),
                        context.phase(),
                        context.capability(Capability::Async),
                    )
                })
            })
            .collect();

        let mut observed: Vec<_> = handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect();
        observed.sort_by(|left, right| left.0.cmp(&right.0));
        assert_eq!(
            observed,
            vec![
                (
                    "app-0".to_owned(),
                    ExecutionMode::Sync,
                    LifecyclePhase::Finally,
                    Some(Availability::Unavailable),
                ),
                (
                    "app-1".to_owned(),
                    ExecutionMode::Async,
                    LifecyclePhase::Finally,
                    Some(Availability::Available),
                ),
                (
                    "app-2".to_owned(),
                    ExecutionMode::Sync,
                    LifecyclePhase::Finally,
                    Some(Availability::Unavailable),
                ),
                (
                    "app-3".to_owned(),
                    ExecutionMode::Async,
                    LifecyclePhase::Finally,
                    Some(Availability::Available),
                ),
            ]
        );
    }

    #[test]
    fn phase_matrix_accepts_only_forward_moves() {
        const ORDER: [LifecyclePhase; 4] = [
            LifecyclePhase::Before,
            LifecyclePhase::Handler,
            LifecyclePhase::After,
            LifecyclePhase::Finally,
        ];
        for (from_index, from) in ORDER.iter().enumerate() {
            for (to_index, to) in ORDER.iter().enumerate() {
                let mut context = make_context("app", &[], ExecutionMode::Sync);
                assert!(context.set_phase(*from));
                assert_eq!(context.phase(), *from);
                assert_eq!(
                    context.set_phase(*to),
                    to_index >= from_index,
                    "from {from:?} to {to:?}"
                );
                let expected = if to_index >= from_index { *to } else { *from };
                assert_eq!(context.phase(), expected, "from {from:?} to {to:?}");
            }
        }
    }

    #[test]
    fn duplicate_capability_boundaries_resolve_to_the_first() {
        let context = ExecutionContext::new(
            ApplicationIdentity::new("tool"),
            Vec::new(),
            ExecutionMode::Sync,
            vec![
                CapabilityBoundary::new(Capability::Async, Availability::Available),
                CapabilityBoundary::new(Capability::Async, Availability::Unavailable),
                CapabilityBoundary::new(Capability::Json, Availability::Reserved),
            ],
            LifecyclePhase::Handler,
        );

        assert_eq!(
            context.capability(Capability::Async),
            Some(Availability::Available)
        );
        assert_eq!(
            context.capability(Capability::Json),
            Some(Availability::Reserved)
        );
        assert_eq!(context.capabilities().len(), 3);
    }

    #[test]
    fn hook_kinds_map_to_their_dispatch_phases() {
        assert_eq!(HookKind::Before.phase(), LifecyclePhase::Before);
        assert_eq!(HookKind::After.phase(), LifecyclePhase::After);
        assert_eq!(HookKind::Finally.phase(), LifecyclePhase::Finally);
    }

    #[test]
    fn clone_owns_its_state_and_context_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<ExecutionContext>();
        assert_send_sync::<CancellationToken>();

        let mut original = make_context("app", &["leaf"], ExecutionMode::Sync);
        let clone = original.clone();
        assert!(original.set_phase(LifecyclePhase::Finally));
        assert_eq!(original.phase(), LifecyclePhase::Finally);
        assert_eq!(clone.phase(), LifecyclePhase::Before);
    }

    struct CountingWaker(std::sync::atomic::AtomicUsize);

    impl std::task::Wake for CountingWaker {
        fn wake(self: std::sync::Arc<Self>) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[test]
    fn token_clone_cancel_is_observed_by_every_clone() {
        let token = CancellationToken::new();
        let clone = token.clone();
        assert!(!token.is_cancelled());
        assert!(!clone.is_cancelled());

        clone.cancel();
        clone.cancel();

        assert!(token.is_cancelled());
        assert!(clone.is_cancelled());
    }

    #[test]
    fn cancelled_future_is_ready_once_cancelled_and_wakes_waiters() {
        use std::future::Future;
        use std::sync::atomic::Ordering;
        use std::task::{Context, Poll};

        let token = CancellationToken::new();
        let waker_state =
            std::sync::Arc::new(CountingWaker(std::sync::atomic::AtomicUsize::new(0)));
        let waker = std::task::Waker::from(waker_state.clone());
        let mut waiter_context = Context::from_waker(&waker);
        let mut cancelled = Box::pin(token.cancelled());

        assert!(matches!(
            cancelled.as_mut().poll(&mut waiter_context),
            Poll::Pending
        ));
        assert_eq!(waker_state.0.load(Ordering::SeqCst), 0);

        token.cancel();

        assert_eq!(waker_state.0.load(Ordering::SeqCst), 1);
        assert!(matches!(
            cancelled.as_mut().poll(&mut waiter_context),
            Poll::Ready(())
        ));
    }

    #[test]
    fn dropped_waiter_future_deregisters_its_waker() {
        use std::future::Future;
        use std::sync::atomic::Ordering;
        use std::task::{Context, Poll};

        let token = CancellationToken::new();
        let dropped_state =
            std::sync::Arc::new(CountingWaker(std::sync::atomic::AtomicUsize::new(0)));
        let live_state = std::sync::Arc::new(CountingWaker(std::sync::atomic::AtomicUsize::new(0)));

        {
            let mut dropped = Box::pin(token.cancelled());
            let dropped_waker = std::task::Waker::from(dropped_state.clone());
            assert!(matches!(
                dropped
                    .as_mut()
                    .poll(&mut Context::from_waker(&dropped_waker)),
                Poll::Pending
            ));
        }

        let mut live = Box::pin(token.cancelled());
        let live_waker = std::task::Waker::from(live_state.clone());
        assert!(matches!(
            live.as_mut().poll(&mut Context::from_waker(&live_waker)),
            Poll::Pending
        ));

        token.cancel();

        assert_eq!(dropped_state.0.load(Ordering::SeqCst), 0);
        assert_eq!(live_state.0.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn dropping_one_waiter_keeps_a_sibling_sharing_the_waker_registered() {
        use std::future::Future;
        use std::task::{Context, Poll};

        let token = CancellationToken::new();
        let shared_state =
            std::sync::Arc::new(CountingWaker(std::sync::atomic::AtomicUsize::new(0)));
        let shared_waker = std::task::Waker::from(shared_state.clone());

        let mut first = Box::pin(token.cancelled());
        let mut second = Box::pin(token.cancelled());
        let mut context = Context::from_waker(&shared_waker);
        assert!(matches!(first.as_mut().poll(&mut context), Poll::Pending));
        assert!(matches!(second.as_mut().poll(&mut context), Poll::Pending));

        drop(first);
        token.cancel();

        // The surviving sibling was still registered under its own id, so
        // cancellation woke the shared task waker instead of nobody.
        assert!(shared_state.0.load(std::sync::atomic::Ordering::SeqCst) >= 1);
        assert!(matches!(
            second.as_mut().poll(&mut context),
            Poll::Ready(())
        ));
    }

    #[test]
    fn context_clones_share_the_token_but_not_phase_state() {
        let original = make_context("app", &["leaf"], ExecutionMode::Sync);
        let mut clone = original.clone();
        assert_eq!(original, clone);
        assert!(!clone.cancellation_token().is_cancelled());

        original.cancellation_token().cancel();

        assert!(clone.cancellation_token().is_cancelled());
        assert!(clone.set_phase(LifecyclePhase::Finally));
        assert_eq!(original.phase(), LifecyclePhase::Before);
    }

    #[test]
    fn distinct_contexts_own_distinct_unrelated_tokens() {
        let first = make_context("app", &["leaf"], ExecutionMode::Sync);
        let second = make_context("app", &["leaf"], ExecutionMode::Sync);
        assert_ne!(first, second);

        first.cancellation_token().cancel();

        assert!(first.cancellation_token().is_cancelled());
        assert!(!second.cancellation_token().is_cancelled());
    }
}
