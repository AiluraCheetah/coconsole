//! Owned runtime wait-edge protocol for dependency resolution: one
//! outbound wait edge per blocked chain, so walking the wait-for graph
//! detects cross-task cycles before they can deadlock.

mod depth_guard;

pub(crate) use depth_guard::ResolutionDepthGuard;

mod attempt;
mod coordinator;
mod edge;

pub(crate) use attempt::{
    AttemptIdentity, AttemptScope, InstalledAttempt, current_attempt, enter_constructor,
    in_constructor,
};
pub(crate) use coordinator::{Coordinator, WaitError};
pub(crate) use edge::{LeaseKey, WaitEdge};
