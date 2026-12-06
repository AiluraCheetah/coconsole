# ADR-11: Freeze and explicit replacement

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

Implicit registration overwrite makes execution depend on non-obvious ordering.

## Decision

Reject duplicate registrations; explicit replacement before freeze. Freeze registry before execution.

## Rationale

Explicit replacement distinguishes intended substitution from duplicate mistakes while freezing yields a stable resolution graph.

## Alternatives

Implicit last-registration-wins and post-freeze mutation are not supported.

## Consequences

Applications and tests must finish composition before executing; test overrides do not permit production mutation.

## References

- [Original decision register: ADR-11](../../references/decisions.md#dependency-injection)
- [Normative requirement SPEC-11](../specifications/dependency-injection.md#spec-11)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#dependency-injection).
- Implementation evidence: pending; see [POC-02: DI and concurrency](../specifications/open-evidence.md#poc-02); [POC-09: test isolation](../specifications/open-evidence.md#poc-09).
