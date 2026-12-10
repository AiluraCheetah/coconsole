# ADR-15: Annotated lifecycle hooks

## Status

Accepted. See [Accepted baseline](README.md#accepted-baseline).

## Context

Commands need predictable validation, observation and cleanup around execution.

## Decision

Annotated hook functions and generated adapters. Before registration order; after/finally reverse. Failed before prevents handler and finalizes initiated hooks. After observes without modifying result. Preserve primary error and report secondary finalization errors.

## Rationale

Ordered hooks are a narrower lifecycle model than a full middleware chain and can preserve the primary outcome.

## Alternatives

Full middleware is deferred initially. Turning after hooks into result transformations conflicts with their observation role.

## Consequences

Test ordering, before failure and error priority. Exact pairing, failure without a primary error, and output timing remain open.

## References

- [Original decision register: ADR-15](../../references/decisions.md#execution-and-io)
- [Normative requirement SPEC-15](../specifications/runtime-and-io.md#spec-15)

## Evidence

- Implementation evidence: pending; see [POC-04: hooks and finalization](../specifications/open-evidence.md#poc-04).
