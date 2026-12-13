# ADR-26: Platform, release, licensing and MSRV

## Status

Accepted. See [Accepted baseline](README.md#accepted-baseline).

## Context

The project targets a public stable-Rust ecosystem release and cross-platform
consumers.

## Decision

Rust 2024, stable Rust, MSRV determined by needs/dependencies
(at least 1.85). The measured minimum is 1.91 — let-chains (1.88) and
`const TypeId::of` (1.91) are demonstrated needs — declared as
`rust-version` in every crate manifest and proven by the MSRV CI
job (issue #66).
Linux/Windows/macOS. Coordinated crate versions initially, documented breaking
changes in alpha. Public GitHub/crates.io distribution, English documentation
and Rustdoc. MIT OR Apache-2.0 target.

## Rationale

Coordinated versions and documented changes help early users while measurements
and dependencies inform toolchain support.

## Alternatives

A fixed unverified MSRV and treating the original MIT-only license as already
dual-licensed before Stage 00.06 are not warranted.

## Consequences

Validate Linux, Windows and macOS. The actual minimum toolchain is
validated (1.91, issue #66); platform validation remains open. Apply dual
licensing separately under Stage 00.06.

## References

- [Original decision register: ADR-26](../../references/decisions.md#agents-packaging-and-quality)
- [Normative requirement SPEC-26](../specifications/quality-and-packaging.md#spec-26)

## Evidence

- MSRV evidence: 1.91 verified — 1.90 fails on `const TypeId::of`, 1.91
  checks all features and passes the library-target tests (the MSRV CI
  job, issue #66). Remaining implementation evidence: pending; see
  [POC-11: features and portability](../specifications/open-evidence.md#poc-11).
