//! Owned runtime wait-edge protocol for dependency resolution (issue #139 / 04.12).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum WaitError {
    Cycle,
    Foreign,
}

#[derive(Clone)]
struct Shared {
    state: Arc<Mutex<State>>,
    next_edge: Arc<AtomicU64>,
}

struct State {
    edges: HashMap<u64, (u64, u64, &'static str)>,
}

pub(crate) struct Coordinator {
    shared: Shared,
    next_attempt: Arc<AtomicU64>,
}

impl Coordinator {
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "Protocol integration is staged for 04.14")
    )]
    pub(crate) fn new() -> Self {
        Self {
            shared: Shared {
                state: Arc::new(Mutex::new(State {
                    edges: HashMap::new(),
                })),
                next_edge: Arc::new(AtomicU64::new(0)),
            },
            next_attempt: Arc::new(AtomicU64::new(0)),
        }
    }

    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "Protocol integration is staged for 04.14")
    )]
    pub(crate) fn attempt(&self) -> Attempt {
        let id = self.next_attempt.fetch_add(1, Ordering::Relaxed) + 1;
        Attempt {
            id,
            shared: self.shared.clone(),
        }
    }

    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "Protocol integration is staged for 04.14")
    )]
    pub(crate) fn wait_for(
        &self,
        from: &Attempt,
        to: &Attempt,
        key: &'static str,
    ) -> Result<WaitEdge, WaitError> {
        if !Arc::ptr_eq(&from.shared.state, &self.shared.state)
            || !Arc::ptr_eq(&to.shared.state, &self.shared.state)
        {
            return Err(WaitError::Foreign);
        }

        let edge_id = self.shared.next_edge.fetch_add(1, Ordering::Relaxed) + 1;
        let mut state = self.shared.state.lock().unwrap();
        if reaches(&state, to.id, from.id) {
            return Err(WaitError::Cycle);
        }
        state.edges.insert(edge_id, (from.id, to.id, key));
        drop(state);
        Ok(WaitEdge {
            edge_id,
            shared: self.shared.clone(),
        })
    }

    #[cfg(test)]
    fn wait_edge_count(&self) -> usize {
        self.shared.state.lock().unwrap().edges.len()
    }
}

#[cfg(test)]
impl Clone for Coordinator {
    fn clone(&self) -> Self {
        Self {
            shared: self.shared.clone(),
            next_attempt: Arc::clone(&self.next_attempt),
        }
    }
}

pub(crate) struct Attempt {
    id: u64,
    shared: Shared,
}

impl Drop for Attempt {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock().unwrap();
        let stale: Vec<u64> = state
            .edges
            .iter()
            .filter(|(_, (from, to, _))| *from == self.id || *to == self.id)
            .map(|(id, _)| *id)
            .collect();
        for id in stale {
            state.edges.remove(&id);
        }
    }
}

pub(crate) struct WaitEdge {
    edge_id: u64,
    shared: Shared,
}

impl Drop for WaitEdge {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock().unwrap();
        state.edges.remove(&self.edge_id);
    }
}

fn reaches(state: &State, from: u64, target: u64) -> bool {
    let mut stack = vec![from];
    let mut visited = HashSet::new();
    while let Some(current) = stack.pop() {
        if current == target {
            return true;
        }
        if !visited.insert(current) {
            continue;
        }
        for (f, t, _) in state.edges.values() {
            if *f == current {
                stack.push(*t);
            }
        }
    }
    false
}

#[cfg(test)]
mod tests;
