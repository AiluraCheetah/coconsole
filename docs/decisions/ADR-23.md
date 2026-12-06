# ADR-23: Persistent application boundary

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

Some consumers are workers and daemons, but the framework is for console applications.

## Decision

Consumer owns worker/daemon loops; framework supplies signals, cancellation and lifecycle only. REPL deferred pending demand.

## Rationale

Consumer-owned loops keep signal and lifecycle support independent from job infrastructure.

## Alternatives

An in-framework supervisor or queue engine is outside scope. REPL is deferred pending demand.

## Consequences

Consumers choose their own long-running loop and graceful shutdown behavior within the supplied primitives.

## References

- [Original decision register: ADR-23](../../references/decisions.md#agents-packaging-and-quality)
- [Normative requirement SPEC-23](../specifications/runtime-and-io.md#spec-23)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#agents-packaging-and-quality).
- Implementation evidence: pending; see [POC-03: execution modes](../specifications/open-evidence.md#poc-03); [POC-04: hooks and finalization](../specifications/open-evidence.md#poc-04).
