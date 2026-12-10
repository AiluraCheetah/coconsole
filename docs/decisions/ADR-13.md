# ADR-13: Separate sync and async execution

## Status

Accepted. See [Accepted baseline](README.md#accepted-baseline).

## Context

Many CLI applications do not need an async runtime, even when async consumers do.

## Decision

Separate sync and async paths. Reject async dependencies, including transitive dependencies, for sync handlers. Optional Tokio; `current_thread` default for async, declarative multithread opt-in. Existing runtime integration deferred.

## Rationale

Distinct execution paths keep sync apps free of hidden runtime cost and expose incompatible dependencies early.

## Alternatives

Mandatory Tokio or async execution and a framework-owned runtime were rejected. Existing-runtime integration is deferred.

## Consequences

Test the sync dependency graph and async runtime selection separately; do not hide transitive async resolution behind blocking.

## References

- [Original decision register: ADR-13](../../references/decisions.md#execution-and-io)
- [Normative requirement SPEC-13](../specifications/runtime-and-io.md#spec-13)

## Evidence

- Implementation evidence: pending; see [POC-03: execution modes](../specifications/open-evidence.md#poc-03); [POC-11: features and portability](../specifications/open-evidence.md#poc-11).
