# ADR-09: Transient and singleton ownership

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

Service usage must respect owned versus shared Rust values.

## Decision

Singleton and transient only initially; lazy initialization. T for transient, `Arc<T>` for singleton. `Arc<dyn Trait>` in MVP for dyn-compatible traits.

## Rationale

Separate lifetime and handle semantics preserve ownership and avoid surprising clones.

## Alternatives

Universal Arc, silent singleton cloning and mandatory Inject were rejected; scoped lifetimes were deferred.

## Consequences

Consumers request owned transient values or shared singleton handles; exact trait binding syntax and ownership bounds need evidence.

## References

- [Original decision register: ADR-09](../../references/decisions.md#dependency-injection)
- [Normative requirement SPEC-09](../specifications/dependency-injection.md#spec-09)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#dependency-injection).
- Implementation evidence: pending; see [POC-02: DI and concurrency](../specifications/open-evidence.md#poc-02).
