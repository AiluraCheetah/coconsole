# ADR-22: Workspace and feature boundaries

## Status

Accepted. See [Accepted baseline](README.md#accepted-baseline).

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

## Amendment (2026-12-10, #307)

The workspace adds one dev-only leaf crate, `coconsole-test-support`,
consumed only as a dev-dependency by the facade and container test targets
to share a single bounded-wait implementation (`complete` /
`complete_immediately`). The leaf has no internal dependencies in any
target kind, carries a permanent zero-internal-dependency constraint, and
is never published (`publish = false`); the architecture guard rejects any
normal edge to it and any outgoing internal edge from it. Every other
requirement above carries forward unchanged: macros stay mandatory in the
public facade, JSON ships enabled by default and disableable, other
capabilities stay optional, no TUI capability is introduced, and testing
and tooling stay out of normal runtime dependencies.

Rationale: #307 requires one shared bounded-wait implementation for in-repo
test targets, but roughly twenty copies had diverged into deadline,
fixed-poll, single-poll, and unbounded strategies. `coconsole-testing`
cannot serve internal crates (it sits downstream of the facade, so reverse
dev edges would be cyclic and are barred above), and per-crate support
homes leave one source per crate rather than one shared source. The
approved test-standardization design rejected this leaf (Alternative D,
2026-12-09) to be revisited only if per-crate copies drift past its
checker; the maintainer decision for #307 explicitly selects the leaf now,
overriding that revisit gate. The cost accepted with it is one shared
failure domain for the test builds of its two consumers and the permanent
zero-dependency constraint on the leaf.

## References

- [Original decision register: ADR-22](../../references/decisions.md#agents-packaging-and-quality)
- [Normative requirement SPEC-22](../specifications/quality-and-packaging.md#spec-22)

## Evidence

- Implementation evidence: pending; see [POC-01: descriptors and parser](../specifications/open-evidence.md#poc-01); [POC-11: features and portability](../specifications/open-evidence.md#poc-11).
