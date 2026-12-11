//! Owned runtime wait-edge protocol for dependency resolution.
//!
//! One resolution chain owns one attempt identity, reused by nested resolution
//! on the same thread. A chain waiting on an in-progress singleton registers at
//! most one outbound wait edge at a time (it is blocked while the edge is
//! live), so inserting the edge before parking and walking the wait-for graph
//! from the owner detects cross-task cycles before they can deadlock.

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
