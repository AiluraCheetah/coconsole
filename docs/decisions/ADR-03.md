# ADR-03: Effective command names

## Status

Accepted. See [Accepted baseline](README.md#accepted-baseline).

## Context

A function name, its annotation, and application composition can each suggest a different CLI name.

## Decision

Effective command name: registration override > explicit annotation > inferred kebab-case function name. Aliases optional.

## Rationale

Clear precedence lets one implementation be reused without forcing every embedder to inherit its inferred name.

## Alternatives

Inference-only naming and mandatory aliases are not part of the accepted contract.

## Consequences

Consumers see the effective name and any explicit aliases; parser, help and introspection must agree.

## References

- [Original decision register: ADR-03](../../references/decisions.md#api-and-composition)
- [Normative requirement SPEC-03](../specifications/commands.md#spec-03)

## Evidence

- Implementation evidence: pending; see [POC-01: descriptors and parser](../specifications/open-evidence.md#poc-01); [POC-06: metadata parity](../specifications/open-evidence.md#poc-06).
