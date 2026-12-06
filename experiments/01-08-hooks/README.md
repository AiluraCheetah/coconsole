# 01.08: hook ordering and finalization

Isolated executable model for issue #30 and POC-04. Run from this directory with
the pinned Rust toolchain: `cargo test --locked` and `cargo run --locked --quiet`.
The latter reproduces [numbered traces](evidence.txt); stdout/stderr are modeled
byte sinks and exit is the modeled result, not the trace printer's exit status.

Both alternatives retain the model's immutable handler result, register before
hooks forward and run observers/finalizers in reverse. Before failure skips the
handler and finalizes only initiated hooks. Failed-before inclusion, observing
handler failures but not pre-dispatch cancellations, and promoting an
observer/finalizer error to the primary error when no primary exists are
**experiment choices**, not policy.

| Choice | Observation |
| --- | --- |
| Commit stdout before finalization | Cleanup failure leaves success bytes next to a failing exit; write error can precede cleanup. |
| Commit stdout after finalization | Framework-owned buffered output avoids that mismatch; a prior cleanup failure means writes are never attempted. |

Recommend testing the deferred path next for framework-owned buffered machine
results. Keep output ordering, hook eligibility, failure precedence and
streaming/explicit writer behavior open. This model does not exercise real I/O
backpressure, signals, panic or process termination, async hooks, or DI.
