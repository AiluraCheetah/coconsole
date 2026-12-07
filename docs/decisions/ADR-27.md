# ADR-27: Root-bound immutable prompt provider

## Status

Accepted design direction by maintainer; repository review in [PR #160](https://github.com/ailuracollective/coconsole/pull/160). Implementation evidence pending.

## Context

[Issue #161](https://github.com/ailuracollective/coconsole/issues/161). ADR-16 and ADR-22 establish optional prompting and modularity but do not define provider selection.

## Decision

Inquire is the sole official optional provider. A public provider-neutral extension contract permits third-party adapters without Clap or Inquire dependencies. Select at most one provider declaratively at the application composition root, including standalone roots. Instantiate once before execution and keep its identity immutable for the application lifetime. No command/group overrides, DI replacement, hooks, flags, environment/config switches, setters or fallback providers. Isolated tests may compose separate roots. Reject duplicate registrations and validate required capabilities before execution.

## Rationale

Separate input resolution from terminal rendering, preserve declarative composition and avoid maintaining multiple official adapters.

## Alternatives

Hard-coded Inquire prevents extension; multiple official adapters increase maintenance; runtime selection undermines the single-root contract. These are design tradeoffs, not measured results.

## Consequences

Stage 06 preserves the boundary; Stage 12 implements optional prompts and conformance. Exact signatures and feature wiring remain pending. Existing stream, cancellation and noninteractive requirements remain in force.

## References

- [SPEC-27](../specifications/runtime-and-io.md#spec-27)
- [Stage 06](../../plan/06-console-results-and-errors.md)
- [Stage 12](../../plan/post-mvp.md)

## Evidence

No prototype or benchmark executed. Validate feature graph, custom adapters, immutable registration, cancellation, terminal restoration, secret handling and JSON/noninteractive behavior before implementation acceptance.
