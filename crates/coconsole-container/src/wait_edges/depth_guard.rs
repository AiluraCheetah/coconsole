//! RAII bound on nested resolution depth for one chain on this thread.

thread_local! {
    /// Depth of the live resolution chain on this thread.
    ///
    /// Singleton construction already bounded by the attempt machinery;
    /// transient construction resolves through the descriptor invoker
    /// directly, so without this counter a self-reentrant transient
    /// constructor (no declared dependency, hence invisible to static
    /// validation) recurses until the stack overflows.
    static RESOLUTION_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Maximum nested resolution depth one chain may reach before resolution
/// fails as a cycle. Deep enough for any declared chain the static validator
/// accepts, shallow enough to stop reentrant recursion well before the
/// thread stack overflows.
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
    use super::{MAX_RESOLUTION_DEPTH, ResolutionDepthGuard};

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
