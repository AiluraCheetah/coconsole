//! Invocation-scoped execution context: identity, capabilities,
//! dispatch phase, and the cooperative cancellation token.

use core::fmt;

use crate::ApplicationIdentity;
use crate::capability::{Availability, Capability, CapabilityBoundary};
use crate::command::ExecutionMode;

use super::cancellation::CancellationToken;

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

/// Invocation-scoped execution context for one selected command.
///
/// An owned value created per invocation and released when it ends;
/// only the dispatcher advances its phase, through `&mut`
/// [`set_phase`](Self::set_phase).
///
/// The context is not a service locator: it holds no registry and does
/// no lookup by type or name — injected services resolve through the
/// application's frozen registry, passed to adapters separately. There
/// is no global or thread-local context, so concurrent invocations
/// cannot observe or mutate each other. The cancellation token
/// deliberately breaks clone independence: clones of one context share
/// its token, while distinct contexts own distinct tokens.
#[derive(Clone)]
pub struct ExecutionContext {
    /// The application identity selected at composition.
    identity: ApplicationIdentity,
    /// Canonical subcommand segments selected for this invocation.
    command_path: Vec<String>,
    /// The execution mode selected for this invocation.
    mode: ExecutionMode,
    /// The capability boundaries in effect for this invocation.
    capabilities: Vec<CapabilityBoundary>,
    /// The dispatch phase this invocation has reached.
    phase: LifecyclePhase,
    /// The cooperative cancellation token for this invocation.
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

/// Ordering rank of a dispatch phase; later phases rank higher.
fn phase_rank(phase: LifecyclePhase) -> u8 {
    match phase {
        LifecyclePhase::Before => 0,
        LifecyclePhase::Handler => 1,
        LifecyclePhase::After => 2,
        LifecyclePhase::Finally => 3,
    }
}

#[cfg(test)]
mod tests {
    use crate::ApplicationIdentity;
    use crate::capability::{Availability, Capability, CapabilityBoundary};
    use crate::command::ExecutionMode;

    use crate::lifecycle::{CancellationToken, ExecutionContext, LifecyclePhase};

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
    fn context_clones_share_the_token_but_not_phase_state() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<ExecutionContext>();
        assert_send_sync::<CancellationToken>();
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
