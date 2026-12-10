# ADR-04: Argument sources and grouped signatures

## Status

Accepted. See [Accepted baseline](README.md#accepted-baseline).

## Context

Handlers need typed user inputs and injected services without a parameter bag.

## Decision

`#[arg]` positional, `#[flag]` option, `#[args]` explicit argument group, unannotated parameters injected. Support direct parameters and grouped structs. No Bag or `Inject<T>` abstraction.

## Rationale

Explicit input roles make signatures describe only what a handler consumes and keep injected types out of CLI metadata.

## Alternatives

Full and partial bags and a mandatory Inject wrapper were rejected.

## Consequences

Unannotated parameters are injection requests, not implicit CLI arguments. Exact parser grammar remains outside this record.

## References

- [Original decision register: ADR-04](../../references/decisions.md#api-and-composition)
- [Normative requirement SPEC-04](../specifications/commands.md#spec-04)

## Evidence

- Implementation evidence: pending; see [POC-01: descriptors and parser](../specifications/open-evidence.md#poc-01).
