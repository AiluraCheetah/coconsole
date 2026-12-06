# ADR-03: Effective command names

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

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

- Approval provenance: the existing [design record](../../references/decisions.md#api-and-composition).
- Implementation evidence: pending; see [POC-01: descriptors and parser](../specifications/open-evidence.md#poc-01); [POC-06: metadata parity](../specifications/open-evidence.md#poc-06).
