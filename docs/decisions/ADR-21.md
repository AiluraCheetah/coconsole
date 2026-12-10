# ADR-21: Canonical human and machine metadata

## Status

Accepted. See [Accepted baseline](README.md#accepted-baseline).

## Context

Agent-facing introspection can drift from what the parser accepts if maintained separately.

## Decision

Canonical effective metadata for parser, help and machine introspection. Basic JSON metadata; JSON Schema additional feature. Identify nonrepresentable custom validations. Explicit independent schema version. Skills and MCP deferred.

## Rationale

One effective metadata source lets parser, help and machine callers describe the same command and evolve schema versions explicitly.

## Alternatives

Separate ad hoc metadata, claims for unrepresentable validators, and mandatory Skills/MCP integration are not selected.

## Consequences

Expose CLI input rather than service or secret data; evidence must demonstrate parity and a lightweight discovery path.

## References

- [Original decision register: ADR-21](../../references/decisions.md#agents-packaging-and-quality)
- [Normative requirement SPEC-21](../specifications/quality-and-packaging.md#spec-21)

## Evidence

- Implementation evidence: pending; see [POC-06: metadata parity](../specifications/open-evidence.md#poc-06); [POC-11: features and portability](../specifications/open-evidence.md#poc-11).
