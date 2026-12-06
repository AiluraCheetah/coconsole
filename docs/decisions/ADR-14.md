# ADR-14: Cooperative cancellation and Rust panic behavior

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

Commands, hooks and long-lived consumers need shutdown semantics consistent with Rust.

## Decision

Cooperative cancellation and RAII. Panics retain natural Rust behavior; do not turn them into business errors.

## Rationale

Cooperative cancellation and RAII let consumers define safe interruption boundaries without promising arbitrary preemption.

## Alternatives

Forced interruption of blocking work and converting panics into ordinary business errors are outside the contract.

## Consequences

Do not promise cleanup hooks after abrupt termination; validate portable behavior before making platform guarantees.

## References

- [Original decision register: ADR-14](../../references/decisions.md#execution-and-io)
- [Normative requirement SPEC-14](../specifications/runtime-and-io.md#spec-14)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#execution-and-io).
- Implementation evidence: pending; see [POC-03: execution modes](../specifications/open-evidence.md#poc-03); [POC-04: hooks and finalization](../specifications/open-evidence.md#poc-04).
