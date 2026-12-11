//! Deterministic owner/waiter rendezvous shared by the concurrent
//! singleton tests: one constructor attempt blocks until the test
//! releases it, so competing callers queue on the singleton slot while
//! it runs. No sleeps: every wait is a condvar wait on explicit state.

#![allow(dead_code)]

use std::sync::{Condvar, Mutex};
pub struct Gate {
    state: Mutex<GateState>,
    changed: Condvar,
}

#[derive(Clone, Copy)]
struct GateState {
    owner_blocked: bool,
    waiters_ready: usize,
    released: bool,
}

impl Gate {
    pub const fn new() -> Self {
        Self {
            state: Mutex::new(GateState {
                owner_blocked: false,
                waiters_ready: 0,
                released: false,
            }),
            changed: Condvar::new(),
        }
    }

    pub fn reset(&self) {
        *self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = GateState {
            owner_blocked: false,
            waiters_ready: 0,
            released: false,
        };
    }

    pub fn owner_block(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.owner_blocked = true;
        self.changed.notify_all();
        while !state.released {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    pub fn wait_owner_blocked(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        while !state.owner_blocked {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    pub fn waiter_ready(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.waiters_ready += 1;
        self.changed.notify_all();
    }

    pub fn wait_waiters_ready(&self, count: usize) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        while state.waiters_ready < count {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    pub fn release(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.released = true;
        self.changed.notify_all();
    }
}
