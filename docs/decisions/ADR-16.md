# ADR-16: Console facade and stream roles

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

Users and machine callers need distinguishable results, diagnostics and input.

## Decision

Composed Console facade; stdout results, stderr diagnostics, stdin input. In JSON mode auxiliary messages go to stderr or are suppressed.

## Rationale

Explicit stream roles keep auxiliary messages out of machine stdout while preserving human diagnostics.

## Alternatives

Mixed diagnostics and primary JSON on stdout is not allowed. Full-screen TUI is excluded.

## Consequences

Consumer stream bypasses are outside framework guarantees; mixed stderr framing still needs a choice.

## References

- [Original decision register: ADR-16](../../references/decisions.md#execution-and-io)
- [Normative requirement SPEC-16](../specifications/runtime-and-io.md#spec-16)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#execution-and-io).
- Implementation evidence: pending; see [POC-05: outputs and framing](../specifications/open-evidence.md#poc-05).
