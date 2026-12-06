# ADR-06: Initial handler signature boundary

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

Generated adapters must preserve ordinary function signatures while supporting typed registration.

## Decision

Ordinary sync/async functions initially, no generics or borrowed dependency parameters. Metadata static where possible and dynamic where necessary.

## Rationale

A narrow initial signature surface allows generated diagnostics and static metadata without guessing type-system behavior.

## Alternatives

Generic handlers and borrowed dependency parameters are outside the initial contract; a fully dynamic metadata model is not the default.

## Consequences

Expansion must diagnose unsupported signatures. Storage/bounds and descriptor representation are not fixed here.

## References

- [Original decision register: ADR-06](../../references/decisions.md#api-and-composition)
- [Normative requirement SPEC-06](../specifications/commands.md#spec-06)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#api-and-composition).
- Implementation evidence: pending; see [POC-01: descriptors and parser](../specifications/open-evidence.md#poc-01); [POC-02: DI and concurrency](../specifications/open-evidence.md#poc-02).
