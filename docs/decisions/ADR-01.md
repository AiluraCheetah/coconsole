# ADR-01: Declarative public component API

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

The framework needs a single public component model that humans and agents can use consistently.

## Decision

Public component declaration/composition is 100% declarative. No parallel manual API or manual factory registration. Ordinary Rust business logic, consumer methods and extension traits remain valid. Macro-generated code may use public-but-hidden technical contracts.

## Rationale

One model keeps declaration, composition, and generated validation aligned without constraining ordinary Rust code.

## Alternatives

A parallel manual component API/factory interface was superseded; making the framework a Laravel Rust dependency or fork was rejected.

## Consequences

Extensions use ordinary Rust methods or traits, not a second component protocol. Hidden generated-code interfaces are not a supported manual surface.

## References

- [Original decision register: ADR-01](../../references/decisions.md#api-and-composition)
- [Normative requirement SPEC-01](../specifications/commands.md#spec-01)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#api-and-composition).
- Implementation evidence: pending; see [POC-01: descriptors and parser](../specifications/open-evidence.md#poc-01).
