# ADR-10: Hybrid dependency validation

## Status

Accepted. See [Accepted baseline](README.md#accepted-baseline).

## Context

Static declarations alone cannot validate an application composed from several independently declared components.

## Decision

Hybrid validation: compile-time declaration checks, pre-execution graph checks and runtime resolution checks. No service instantiation to validate presence. Missing required dependency is an error. Optional absence is None; registered construction failures propagate.

## Rationale

Validation at each boundary finds compatible errors without constructing business services for metadata or presence checks.

## Alternatives

Compile-time-only or runtime-only validation does not meet the selected contract; absence and constructor failure must not be conflated.

## Consequences

A present-but-failing optional service still fails; graph validation must be safe before execution.

## References

- [Original decision register: ADR-10](../../references/decisions.md#dependency-injection)
- [Normative requirement SPEC-10](../specifications/dependency-injection.md#spec-10)

## Evidence

- Implementation evidence: pending; see [POC-02: DI and concurrency](../specifications/open-evidence.md#poc-02); [POC-03: execution modes](../specifications/open-evidence.md#poc-03).
