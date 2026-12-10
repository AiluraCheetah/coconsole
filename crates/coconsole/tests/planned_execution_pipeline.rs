//! Direct planned-pipeline pins (#224, Stage 05.21): the interactive
//! confirmer paths and failure short-circuits of `run_planned`,
//! exercised without a composed application. The composed-application
//! cases live in `planned_execution.rs`; together both suites pin the
//! gate order: prepare -> dry-run/simulate -> protection ->
//! confirmation -> apply, with failures propagating verbatim and apply
//! running only after authorization succeeds.

use std::cell::RefCell;

use coconsole::{Authorization, CommandError, Plan, PlannedOutcome, run_planned};

/// Direct pipeline pins for the interactive confirmer and failure
/// short-circuits, using the same plan shape as the composed cases.
struct DirectPlan {
    needs_confirmation: bool,
    protected: bool,
}

impl Plan for DirectPlan {
    fn requires_confirmation(&self) -> bool {
        self.needs_confirmation
    }

    fn protection_error(&self) -> Option<CommandError> {
        self.protected
            .then(|| CommandError::general("target is protected"))
    }
}

fn direct_plan(needs_confirmation: bool, protected: bool) -> DirectPlan {
    DirectPlan {
        needs_confirmation,
        protected,
    }
}

#[test]
fn interactive_confirmer_approval_applies_after_confirmation() {
    let events = RefCell::new(Vec::new());
    let authorization = Authorization::new(false, false, false, true);
    let mut confirmer = |plan: &DirectPlan| {
        events.borrow_mut().push("confirm");
        assert!(plan.needs_confirmation);
        Ok(true)
    };
    let outcome = run_planned(
        authorization,
        || {
            events.borrow_mut().push("prepare");
            Ok(direct_plan(true, false))
        },
        |_plan| {
            events.borrow_mut().push("simulate");
            Ok("simulated")
        },
        |_plan, _auth| {
            events.borrow_mut().push("apply");
            Ok("applied")
        },
        Some(&mut confirmer),
    )
    .unwrap();

    assert!(matches!(outcome, PlannedOutcome::Applied("applied")));
    assert!(outcome.is_applied());
    assert_eq!(*events.borrow(), ["prepare", "confirm", "apply"]);
}

#[test]
fn interactive_confirmer_declines_and_nothing_applies() {
    let events = RefCell::new(Vec::new());
    let authorization = Authorization::new(false, false, false, true);
    let mut confirmer = |_plan: &DirectPlan| {
        events.borrow_mut().push("confirm");
        Ok(false)
    };
    let error = run_planned(
        authorization,
        || {
            events.borrow_mut().push("prepare");
            Ok(direct_plan(true, false))
        },
        |_plan| {
            events.borrow_mut().push("simulate");
            Ok("simulated")
        },
        |_plan, _auth| {
            events.borrow_mut().push("apply");
            Ok("applied")
        },
        Some(&mut confirmer),
    )
    .unwrap_err();

    assert_eq!(error.exit_code(), 1);
    assert_eq!(
        error.message(),
        "operation cancelled: confirmation declined"
    );
    assert_eq!(*events.borrow(), ["prepare", "confirm"]);
}

#[test]
fn interactive_without_confirmer_fails_closed() {
    let events = RefCell::new(Vec::new());
    let authorization = Authorization::new(false, false, false, true);
    let error = run_planned(
        authorization,
        || {
            events.borrow_mut().push("prepare");
            Ok(direct_plan(true, false))
        },
        |_plan| {
            events.borrow_mut().push("simulate");
            Ok("simulated")
        },
        |_plan, _auth| {
            events.borrow_mut().push("apply");
            Ok("applied")
        },
        None,
    )
    .unwrap_err();

    assert_eq!(error.exit_code(), 1);
    assert!(
        error.message().contains("no confirmer"),
        "message: {}",
        error.message()
    );
    assert_eq!(*events.borrow(), ["prepare"]);
}

#[test]
fn confirmer_failure_propagates_without_applying() {
    let events = RefCell::new(Vec::new());
    let authorization = Authorization::new(false, false, false, true);
    let mut confirmer = |_plan: &DirectPlan| {
        events.borrow_mut().push("confirm");
        Err(CommandError::general("prompt unavailable"))
    };
    let error = run_planned(
        authorization,
        || {
            events.borrow_mut().push("prepare");
            Ok(direct_plan(true, false))
        },
        |_plan| {
            events.borrow_mut().push("simulate");
            Ok("simulated")
        },
        |_plan, _auth| {
            events.borrow_mut().push("apply");
            Ok("applied")
        },
        Some(&mut confirmer),
    )
    .unwrap_err();

    assert_eq!(error.message(), "prompt unavailable");
    assert_eq!(*events.borrow(), ["prepare", "confirm"]);
}

#[test]
fn prepare_failure_short_circuits_everything_after_it() {
    let events = RefCell::new(Vec::new());
    let authorization = Authorization::new(true, false, false, false);
    let error = run_planned(
        authorization,
        || {
            events.borrow_mut().push("prepare");
            Err(CommandError::general("cannot prepare"))
        },
        |_plan: &DirectPlan| {
            events.borrow_mut().push("simulate");
            Ok("simulated")
        },
        |_plan, _auth| {
            events.borrow_mut().push("apply");
            Ok("applied")
        },
        None,
    )
    .unwrap_err();

    assert_eq!(error.message(), "cannot prepare");
    assert_eq!(*events.borrow(), ["prepare"]);
}

#[test]
fn simulate_failure_propagates_without_applying() {
    let events = RefCell::new(Vec::new());
    let authorization = Authorization::new(true, false, false, false);
    let error = run_planned(
        authorization,
        || {
            events.borrow_mut().push("prepare");
            Ok(direct_plan(true, true))
        },
        |_plan: &DirectPlan| -> Result<&str, CommandError> {
            events.borrow_mut().push("simulate");
            Err(CommandError::general("cannot simulate"))
        },
        |_plan, _auth| {
            events.borrow_mut().push("apply");
            Ok("applied")
        },
        None,
    )
    .unwrap_err();

    assert_eq!(error.message(), "cannot simulate");
    assert_eq!(*events.borrow(), ["prepare", "simulate"]);
}
