# ADR-05: Root applications

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

Small executables may have one operation and no command hierarchy.

## Decision

Root command for applications without subcommands; no mandatory `console.rs` for tiny applications.

## Rationale

Using the normal command model avoids special infrastructure for a one-command program.

## Alternatives

A separate application macro and a mandatory composition file for all apps were not selected.

## Consequences

Root-only programs can stay small; coexistence with subcommands is not decided by this ADR.

## References

- [Original decision register: ADR-05](../../references/decisions.md#api-and-composition)
- [Normative requirement SPEC-05](../specifications/commands.md#spec-05)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#api-and-composition).
- Implementation evidence: pending; see [POC-01: descriptors and parser](../specifications/open-evidence.md#poc-01).
