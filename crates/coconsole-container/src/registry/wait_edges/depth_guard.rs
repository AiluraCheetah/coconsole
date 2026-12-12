//! RAII bound on nested resolution depth for one chain on this thread.

thread_local! {
    /// Depth of the live resolution chain on this thread. Bounds
    /// self-reentrant transient construction, which no declared
    /// dependency (hence no static validation) reveals.
    static RESOLUTION_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Maximum nested resolution depth before resolution fails as a cycle.
pub(crate) const MAX_RESOLUTION_DEPTH: u32 = 256;

/// RAII depth guard for one resolution step.
///
/// Entering increments the thread-local depth; dropping decrements it
/// (including during unwinding), so a failed or panicking constructor never
/// leaks depth into later resolutions on the same thread.
pub(crate) struct ResolutionDepthGuard;

impl ResolutionDepthGuard {
    /// Enters one resolution step. Returns `None` when the chain already sits
    /// at [`MAX_RESOLUTION_DEPTH`]; callers map that to a cycle error instead
    /// of recursing further.
    pub(crate) fn enter() -> Option<Self> {
        RESOLUTION_DEPTH.with(|cell| {
            let depth = cell.get();
            if depth >= MAX_RESOLUTION_DEPTH {
                None
            } else {
                cell.set(depth + 1);
                Some(Self)
            }
        })
    }
}

impl Drop for ResolutionDepthGuard {
    fn drop(&mut self) {
        RESOLUTION_DEPTH.with(|cell| cell.set(cell.get().saturating_sub(1)));
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn resolution_depth_guard_drop_restores_capacity() {
        use super::{MAX_RESOLUTION_DEPTH, ResolutionDepthGuard};

        drop(ResolutionDepthGuard::enter().expect("first guard"));
        let mut guards = Vec::new();
        for _ in 0..MAX_RESOLUTION_DEPTH {
            guards.push(ResolutionDepthGuard::enter());
        }
        assert!(
            guards.iter().all(Option::is_some),
            "a dropped guard must restore the full depth budget"
        );
    }
}
