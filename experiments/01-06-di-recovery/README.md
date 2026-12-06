# 01.06: Concurrent singleton recovery

[Coconsole #28](https://github.com/ailuracollective/coconsole/issues/28) |
[POC-02](../../docs/specifications/open-evidence.md#poc-02)

This separate crate exercises the state/ownership model only. It is not a
production scheduler, dependency API, or timeout policy.

```sh
cd experiments/01-06-di-recovery
cargo +1.100.1 test --locked
```

Linux/Rust 1.100.1 reference run: five tests passed, including these traces:

- Direct: attempt 1 owns A, requests A, observes Cycle, releases A. Indirect:
  attempt 1 owns A then B, requests A, rejects the cycle, releases both slots.
- Cross-task: attempt 1 owns A; attempt 2 owns B. A barrier makes both leases
  live before either second request. Whichever inserts the second wait edge
  sees the cycle; the first wait wakes, then its deliberately failing fallback
  returns Failed. Neither result was TimedOut. A fresh attempt succeeds.
- Eight workers requesting X publish one successful value and observe the same
  Arc identity. Failure and cooperative owner cancellation both leave X
  eligible for a fresh attempt. A timed-out waiter removes only its own edge,
  leaving the owner free to publish.

In this model a global lock covers slot and wait-graph transitions, not user
factories. Every live attempt has at most one outgoing wait edge; slot reset
cleans its incoming edges before notifying waiters. A per-key OnceLock-like
cell could reduce shared synchronization for independent services, but alone
does not represent cycles spanning two pending keys. A local stack detects
recursion within one attempt but not between attempts. The fixture tests a
wait-for graph rather than running a comparator that can hang. Waking all
callers and competing to retry is simple but can cause extra wakeups; handing
off to one eligible waiter might reduce contention but needs crash and fairness
tests. The experiment does not establish a production cost model.

Independent OS threads drive logical resolution attempts. It does not test
migration, multiple outstanding waits per async task, async future drop, or
preempting arbitrary constructor code. Cancellation here is a recoverable
constructor result at an explicit safe point. Test the async wake/drop protocol
and stronger scheduling invariants before porting this model.
