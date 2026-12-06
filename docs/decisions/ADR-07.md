# ADR-07: Clap and CLI option conventions

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

Parser, help and global flags must behave consistently across small and grouped applications.

## Decision

Clap selected. Single-character optional short flags; global flags before or after subcommands; reject collisions. Built-in help/version, JSON according to feature, others opt-in.

## Rationale

Clap is the selected parser; it still needs integration tests for effective scopes and option constraints.

## Alternatives

Alternative parsers were considered; a custom parser was rejected absent a fundamental limitation. Multi-character short flags were rejected.

## Consequences

Detect collisions before command execution; optional flags beyond the agreed built-ins must not appear by default.

## References

- [Original decision register: ADR-07](../../references/decisions.md#api-and-composition)
- [Normative requirement SPEC-07](../specifications/commands.md#spec-07)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#api-and-composition).
- Implementation evidence: pending; see [POC-01: descriptors and parser](../specifications/open-evidence.md#poc-01); [POC-06: metadata parity](../specifications/open-evidence.md#poc-06).
