# ADR-26: Platform, release, licensing and MSRV

## Status

Accepted design baseline. This record imports an existing decision; it does not
claim the implementation or its POCs have passed.

## Context

The project targets a public stable-Rust ecosystem release and cross-platform consumers.

## Decision

Rust 2024, stable Rust, MSRV determined by needs/dependencies (at least 1.85). Linux/Windows/macOS. Coordinated crate versions initially, documented breaking changes in alpha. Public GitHub/crates.io distribution, English documentation and Rustdoc. MIT OR Apache-2.0 target.

## Rationale

Coordinated versions and documented changes help early users while measurements and dependencies inform toolchain support.

## Alternatives

A fixed unverified MSRV and treating the original MIT-only license as already dual-licensed before Stage 00.06 are not warranted.

## Consequences

Validate Linux, Windows and macOS, and the actual minimum toolchain. Apply dual licensing separately under Stage 00.06.

## References

- [Original decision register: ADR-26](../../references/decisions.md#agents-packaging-and-quality)
- [Normative requirement SPEC-26](../specifications/quality-and-packaging.md#spec-26)

## Evidence

- Approval provenance: the existing [design record](../../references/decisions.md#agents-packaging-and-quality).
- Implementation evidence: pending; see [POC-11: features and portability](../specifications/open-evidence.md#poc-11).
