# ADR-22: Workspace and feature boundaries

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

Runtime, declarative macros, persistence, tests and tooling have different dependency costs.

## Decision

Modular workspace: coconsole, core, container, macros, config, testing, cli. Macros mandatory in public facade; JSON default and disableable. Other capabilities optional; no TUI.

## Rationale

A modular workspace and optional capabilities make it possible to verify a small synchronous consumer.

## Alternatives

A smaller two-crate layout was not selected; optional public facade macros were superseded. TUI/Ratatui is excluded.

## Consequences

Keep testing and tooling out of normal runtime dependencies. Feature names, propagation and resolved dependency graph need validation.

## References

- [Original decision register: ADR-22](../../references/decisions.md#agents-packaging-and-quality)
- [Normative requirement SPEC-22](../specifications/quality-and-packaging.md#spec-22)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#agents-packaging-and-quality).
- Implementation evidence: pending; see [POC-01: descriptors and parser](../specifications/open-evidence.md#poc-01); [POC-11: features and portability](../specifications/open-evidence.md#poc-11).
