# ADR-25: Evidence-based performance budgets

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

Illustrative resource targets were discussed before comparable measurements existed.

## Decision

Relative and absolute performance budgets established after benchmarks; CI regression checks with measured tolerances.

## Rationale

Equivalent workloads and reproducible measurements establish a defensible absolute and relative budget.

## Alternatives

The earlier example targets of 1/2 MB binary size, 5 ms startup and 5 MB RAM were illustrative, not accepted limits.

## Consequences

Do not announce numeric limits or CI thresholds until measurements and variability justify them.

## References

- [Original decision register: ADR-25](../../references/decisions.md#agents-packaging-and-quality)
- [Normative requirement SPEC-25](../specifications/quality-and-packaging.md#spec-25)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#agents-packaging-and-quality).
- Implementation evidence: pending; see [POC-10: benchmarks](../specifications/open-evidence.md#poc-10); [POC-11: features and portability](../specifications/open-evidence.md#poc-11).
