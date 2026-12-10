# ADR-12: Singleton retry and cycle detection

## Status

Accepted. See [Accepted baseline](README.md#accepted-baseline).

## Context

Lazy initialization can fail, be cancelled, or depend on another in-flight service.

## Decision

Failed/cancelled singleton initialization allows later retry; no duplicate successful instances. Detect cycles in declared graph and during resolution, including concurrent cases.

## Rationale

Recoverability and graph/resolution checks are necessary without permanently poisoning a lazy instance or leaving waiters deadlocked.

## Alternatives

Permanent failure caching and a recursion stack as the sole mechanism are insufficient for this contract. No cell algorithm is selected.

## Consequences

One successful instance per application; the synchronization protocol and waiter outcomes remain experimental.

## References

- [Original decision register: ADR-12](../../references/decisions.md#dependency-injection)
- [Normative requirement SPEC-12](../specifications/dependency-injection.md#spec-12)

## Evidence

- Implementation evidence: pending; see [POC-02: DI and concurrency](../specifications/open-evidence.md#poc-02).
