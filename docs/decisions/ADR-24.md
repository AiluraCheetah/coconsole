# ADR-24: Isolated application testing

## Status

Accepted. See [Accepted baseline](README.md#accepted-baseline).

## Context

Container state, environment, and streams can otherwise leak between invocations or tests.

## Decision

Isolated per-application test container, environment, input and output; declarative test-only overrides.

## Rationale

An isolated application exercises real behavior with explicit fixtures while preserving declarative composition.

## Alternatives

Process-global mutable fixtures and production manual overrides are not part of the accepted test model.

## Consequences

Verify isolation, especially when async tests or singleton consumers run concurrently.

## References

- [Original decision register: ADR-24](../../references/decisions.md#agents-packaging-and-quality)
- [Normative requirement SPEC-24](../specifications/quality-and-packaging.md#spec-24)

## Evidence

- Implementation evidence: pending; see [POC-09: test isolation](../specifications/open-evidence.md#poc-09).
