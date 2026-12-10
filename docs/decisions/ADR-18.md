# ADR-18: TOML and configuration boundaries

## Status

Accepted. See [Accepted baseline](README.md#accepted-baseline).

## Context

Effective loading and persisted document editing have different responsibilities.

## Decision

TOML only official persistent format. Figment vs lightweight own loader determined by equivalent POC/benchmarks. Separate loader/store/environment/paths.

## Rationale

One official persistent format narrows the compatibility surface while separate layers let implementation choices be benchmarked.

## Alternatives

Multiple official formats were rejected. Figment and a lightweight loader are alternatives still pending equivalent evidence.

## Consequences

The approved format does not select the loader. Keep environment and path resolution separate from persistent editing.

## References

- [Original decision register: ADR-18](../../references/decisions.md#configuration)
- [Normative requirement SPEC-18](../specifications/configuration.md#spec-18)

## Evidence

- Implementation evidence: pending; see [POC-07: configuration engine](../specifications/open-evidence.md#poc-07); [POC-08: persistent storage](../specifications/open-evidence.md#poc-08).
