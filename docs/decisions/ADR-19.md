# ADR-19: Layered configuration and environment

## Status

Accepted. See [Accepted baseline](README.md#accepted-baseline).

## Context

A command may combine invocation overrides, environment values, project defaults and user settings.

## Decision

Explicit overrides > environment > project > user > defaults. Recursively merge tables and replace arrays. Native platform directories, declared local path. Typed config and injectable Environment; optional isolated dotenv.

## Rationale

One precedence order and explicit merge semantics make effective configuration predictable across platforms.

## Alternatives

Implicit flag mappings, array concatenation and global environment mutation by dotenv are outside the contract.

## Consequences

Test precedence, recursion and array replacement; dotenv placement and exact path details are not fixed here.

## References

- [Original decision register: ADR-19](../../references/decisions.md#configuration)
- [Normative requirement SPEC-19](../specifications/configuration.md#spec-19)

## Evidence

- Implementation evidence: pending; see [POC-07: configuration engine](../specifications/open-evidence.md#poc-07); [POC-08: persistent storage](../specifications/open-evidence.md#poc-08).
