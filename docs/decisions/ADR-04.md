# ADR-04: Argument sources and grouped signatures

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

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

- Approval provenance: the existing [design record](../../references/decisions.md#api-and-composition).
- Implementation evidence: pending; see [POC-01: descriptors and parser](../specifications/open-evidence.md#poc-01).
