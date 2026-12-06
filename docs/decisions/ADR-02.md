# ADR-02: Explicit composition and generated descriptors

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

Commands need discoverable metadata while preserving callable business functions.

## Decision

Preserve original functions and generate descriptors; register explicitly in `console.rs`. No mandatory discovery. Separate Commands (registration) and Console (I/O).

## Rationale

Explicit composition makes the command tree reviewable; preserving the function allows direct calls and tests.

## Alternatives

Automatic discovery as the default, replacing functions with descriptors, and requiring a separate registration macro were not selected.

## Consequences

Registration and terminal I/O stay separate. Namespace/hygiene and descriptor representation still require validation.

## References

- [Original decision register: ADR-02](../../references/decisions.md#api-and-composition)
- [Normative requirement SPEC-02](../specifications/commands.md#spec-02)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#api-and-composition).
- Implementation evidence: pending; see [POC-01: descriptors and parser](../specifications/open-evidence.md#poc-01).
