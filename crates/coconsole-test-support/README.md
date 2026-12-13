# coconsole-test-support

> [!NOTE]
> Coconsole is under active development; APIs, configuration, and
> documentation are subject to change without notice.

Shared harness helpers for the workspace's own tests: bounded waits
for futures and blocking work, deterministic synchronization gates,
stream fixtures, shared error fixtures, and a call recorder. This
crate is a dev-only leaf (`publish = false`): it depends on no other
workspace crate and uses only `std`, so framework tests can share one
bounded-wait implementation without pulling the facade into the
harness (ADR-22 amendment, #307).

## What's inside

| Area | Contents |
| --- | --- |
| Bounded waits | `complete` (10s poll deadline), `complete_within`, `complete_immediately`, `poll`, `run_bounded` (spawned-thread watchdog) |
| Synchronization | `Gate` (sync rendezvous), `AsyncGate` (waker-based), `CountingWaker`/`counting_waker` |
| Streams | `SharedBuffer` (cloneable in-memory writer), `ScriptedWriter` (the one scripted sink double: per-call accept/partial/error/gated steps, clone-shared observations), `BlockingReader` |
| Records & errors | `record_call`/`take_calls`, `MessageError`, `OuterError`/`RootError` source-chain fixtures |

## Example

```rust
use coconsole_test_support::{AsyncGate, complete, record_call, take_calls};

let gate = AsyncGate::new();
record_call("started");
gate.open();

complete(gate.wait());
assert_eq!(take_calls(), ["started"]);
```

## Boundaries

- **Internal only**: consumed as a dev-dependency by in-repo tests
  (facade and container). It is never published, never a normal
  dependency of a framework crate, and carries a permanent
  zero-internal-dependency constraint enforced by the architecture
  checker.
- **Not the consumer API**: application authors use the planned
  `coconsole-testing` crate (Stage 08), not this leaf. Helpers land
  here only when at least two in-repo test sites need them.
- **No production behavior**: nothing in this crate is linked into
  shipped binaries.

## Verification

From the repository root, with the pinned toolchain:

```sh
cargo test -p coconsole-test-support --locked
cargo clippy -p coconsole-test-support --all-targets --locked -- -D warnings
```

See [ADR-22](../../docs/decisions/ADR-22.md) for the leaf decision
and [docs/testing/README.md](../../docs/testing/README.md) for the
test architecture this crate supports.
