# ADR-08: Annotated service constructors

## Status

Accepted. See [Accepted baseline](README.md#accepted-baseline).

## Context

Service declarations need the same declarative boundary as commands.

## Decision

Services exclusively annotated constructor functions with generated descriptors. No manual factories or struct field injection in initial public API.

## Rationale

Generated descriptors make dependencies visible for validation without a public handwritten registry interface.

## Alternatives

Manual service factories were superseded and field injection is excluded initially.

## Consequences

Service composition uses generated descriptors; registration does not establish a second API.

## References

- [Original decision register: ADR-08](../../references/decisions.md#dependency-injection)
- [Normative requirement SPEC-08](../specifications/dependency-injection.md#spec-08)

## Evidence

- Implementation evidence: pending; see [POC-01: descriptors and parser](../specifications/open-evidence.md#poc-01); [POC-02: DI and concurrency](../specifications/open-evidence.md#poc-02).
