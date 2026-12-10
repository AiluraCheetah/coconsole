use super::{
    Authorization, CancellationToken, ExecutionContext, HookKind, LifecycleOutcome, LifecyclePhase,
    Plan, PlannedDecision, PlannedOutcome, SecondaryFailure, confirmation_declined,
    confirmation_required, planned_decision,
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
    let outcome = LifecycleOutcome::new(CommandOutcome::Success(String::from("value")), Vec::new());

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

struct CountingWaker {
    wakes: std::sync::atomic::AtomicUsize,
    woken: std::sync::atomic::AtomicBool,
}

impl CountingWaker {
    fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            wakes: std::sync::atomic::AtomicUsize::new(0),
            woken: std::sync::atomic::AtomicBool::new(false),
        })
    }
}

impl std::task::Wake for CountingWaker {
    fn wake(self: std::sync::Arc<Self>) {
        self.wakes.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.woken.store(true, std::sync::atomic::Ordering::SeqCst);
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
    let waker_state = CountingWaker::new();
    let waker = std::task::Waker::from(waker_state.clone());
    let mut waiter_context = Context::from_waker(&waker);
    let mut cancelled = Box::pin(token.cancelled());

    assert!(matches!(
        cancelled.as_mut().poll(&mut waiter_context),
        Poll::Pending
    ));
    assert_eq!(waker_state.wakes.load(Ordering::SeqCst), 0);

    token.cancel();

    assert_eq!(waker_state.wakes.load(Ordering::SeqCst), 1);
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
    let dropped_state = CountingWaker::new();
    let live_state = CountingWaker::new();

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

    assert_eq!(dropped_state.wakes.load(Ordering::SeqCst), 0);
    assert_eq!(live_state.wakes.load(Ordering::SeqCst), 1);
}

#[test]
fn dropping_one_waiter_keeps_a_sibling_sharing_the_waker_registered() {
    use std::future::Future;
    use std::task::{Context, Poll};

    let token = CancellationToken::new();
    let shared_state = CountingWaker::new();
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
    assert!(shared_state.wakes.load(std::sync::atomic::Ordering::SeqCst) >= 1);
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

#[test]
fn cancel_racing_waker_registration_never_loses_the_wakeup() {
    use std::future::Future;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::task::{Context, Poll, Waker};
    use std::time::{Duration, Instant};

    // Adopted from the independent verifier probes for #211.
    let deadline = Instant::now() + Duration::from_secs(30);
    for iteration in 0..512 {
        let token = CancellationToken::new();
        let start = Arc::new(AtomicBool::new(false));
        let cancelling = {
            let token = token.clone();
            let start = start.clone();
            std::thread::spawn(move || {
                while !start.load(Ordering::SeqCst) {
                    std::hint::spin_loop();
                }
                token.cancel();
            })
        };
        let state = CountingWaker::new();
        let waker = Waker::from(state.clone());
        let mut waiter_context = Context::from_waker(&waker);
        let mut future = Box::pin(token.cancelled());
        start.store(true, Ordering::SeqCst);

        let mut registered = false;
        loop {
            match future.as_mut().poll(&mut waiter_context) {
                Poll::Ready(()) => break,
                Poll::Pending => {
                    registered = true;
                    while !state.woken.swap(false, Ordering::SeqCst) {
                        assert!(
                            Instant::now() < deadline,
                            "lost wakeup at iteration {iteration}"
                        );
                        std::hint::spin_loop();
                    }
                }
            }
        }
        cancelling.join().unwrap();
        if registered {
            assert!(
                state.wakes.load(Ordering::SeqCst) >= 1,
                "iteration {iteration}: registered waker was never woken"
            );
        }
    }
}

#[test]
fn cancel_wakes_every_registered_waiter_exactly_once() {
    use std::future::Future;
    use std::sync::atomic::Ordering;
    use std::task::{Context, Poll, Waker};

    let token = CancellationToken::new();
    let states: Vec<_> = (0..3).map(|_| CountingWaker::new()).collect();
    let wakers: Vec<Waker> = states
        .iter()
        .map(|state| Waker::from(state.clone()))
        .collect();
    let mut futures: Vec<_> = (0..3).map(|_| Box::pin(token.cancelled())).collect();

    for (future, waker) in futures.iter_mut().zip(&wakers) {
        let mut context = Context::from_waker(waker);
        assert!(matches!(future.as_mut().poll(&mut context), Poll::Pending));
    }
    token.cancel();
    for (index, (future, waker)) in futures.iter_mut().zip(&wakers).enumerate() {
        assert_eq!(
            states[index].wakes.load(Ordering::SeqCst),
            1,
            "waiter {index}"
        );
        let mut context = Context::from_waker(waker);
        assert!(matches!(
            future.as_mut().poll(&mut context),
            Poll::Ready(())
        ));
    }
}

#[test]
fn cancel_after_waiter_drop_completes_without_deadlock() {
    use std::future::Future;
    use std::task::{Context, Poll, Waker};

    let token = CancellationToken::new();
    {
        let waker = Waker::from(CountingWaker::new());
        let mut context = Context::from_waker(&waker);
        let mut future = Box::pin(token.cancelled());
        assert!(matches!(future.as_mut().poll(&mut context), Poll::Pending));
    }
    token.cancel();
    assert!(token.is_cancelled());
}

struct TestPlan {
    needs_confirmation: bool,
    protected: bool,
}

impl Plan for TestPlan {
    fn requires_confirmation(&self) -> bool {
        self.needs_confirmation
    }

    fn protection_error(&self) -> Option<CommandError> {
        self.protected
            .then(|| CommandError::general("target is protected"))
    }
}

fn test_plan(needs_confirmation: bool, protected: bool) -> TestPlan {
    TestPlan {
        needs_confirmation,
        protected,
    }
}

#[test]
fn authorization_defaults_to_no_grants_and_exposes_its_inputs() {
    let default = Authorization::default();
    assert!(!default.dry_run());
    assert!(!default.confirmed());
    assert!(!default.force());
    assert!(!default.interactive());

    const FULL: Authorization = Authorization::new(true, true, true, true);
    assert!(FULL.dry_run());
    assert!(FULL.confirmed());
    assert!(FULL.force());
    assert!(FULL.interactive());
    assert_ne!(FULL, default);
}

#[test]
fn dry_run_decides_simulate_before_protection_or_confirmation() {
    let plan = test_plan(true, true);
    let authorization = Authorization::new(true, false, false, false);

    assert_eq!(
        planned_decision(&plan, authorization).unwrap(),
        PlannedDecision::Simulate
    );
}

#[test]
fn protection_blocks_apply_even_with_force_and_confirmation() {
    let plan = test_plan(false, true);
    let authorization = Authorization::new(false, true, true, true);

    let error = planned_decision(&plan, authorization).unwrap_err();
    assert_eq!(error.message(), "target is protected");
    assert_eq!(error.exit_code(), 1);
}

#[test]
fn protection_is_decided_before_the_confirmation_gate() {
    let plan = test_plan(true, true);
    let authorization = Authorization::new(false, false, false, false);

    let error = planned_decision(&plan, authorization).unwrap_err();
    assert_eq!(error.message(), "target is protected");
}

#[test]
fn interactive_unconfirmed_plan_decides_confirmation_required() {
    let plan = test_plan(true, false);
    let authorization = Authorization::new(false, false, false, true);

    assert_eq!(
        planned_decision(&plan, authorization).unwrap(),
        PlannedDecision::ConfirmationRequired
    );
}

#[test]
fn noninteractive_unconfirmed_plan_fails_closed() {
    let plan = test_plan(true, false);
    let authorization = Authorization::new(false, false, true, false);

    let error = planned_decision(&plan, authorization).unwrap_err();
    assert_eq!(
        error.message(),
        "confirmation required: re-run with --yes in non-interactive mode"
    );
    assert_eq!(error.kind(), CommandErrorKind::GeneralFailure);
    assert_eq!(error.exit_code(), 1);
}

#[test]
fn confirmed_or_unconditional_plans_decide_apply() {
    let authorization = Authorization::new(false, true, false, false);
    assert_eq!(
        planned_decision(&test_plan(true, false), authorization).unwrap(),
        PlannedDecision::Apply
    );
    assert_eq!(
        planned_decision(&test_plan(false, false), Authorization::default()).unwrap(),
        PlannedDecision::Apply
    );
}

#[test]
fn planned_gate_errors_are_general_failures() {
    let required = confirmation_required();
    assert_eq!(required.kind(), CommandErrorKind::GeneralFailure);
    assert_eq!(
        required.message(),
        "confirmation required: re-run with --yes in non-interactive mode"
    );

    let declined = confirmation_declined();
    assert_eq!(declined.kind(), CommandErrorKind::GeneralFailure);
    assert_eq!(
        declined.message(),
        "operation cancelled: confirmation declined"
    );
}

#[test]
fn planned_outcome_distinguishes_simulated_from_applied() {
    let simulated: PlannedOutcome<&str, &str> = PlannedOutcome::Simulated("would");
    assert!(simulated.is_simulated());
    assert!(!simulated.is_applied());
    assert_eq!(simulated.simulated(), Some(&"would"));
    assert_eq!(simulated.applied(), None);

    let applied: PlannedOutcome<&str, &str> = PlannedOutcome::Applied("done");
    assert!(applied.is_applied());
    assert!(!applied.is_simulated());
    assert_eq!(applied.applied(), Some(&"done"));
    assert_eq!(applied.simulated(), None);
}
