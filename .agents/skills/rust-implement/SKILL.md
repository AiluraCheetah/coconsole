---
name: rust-implement
description: Implement or refactor Rust code in Coconsole. Use when changing a crate, public API, command declaration, procedural macro, runtime behavior, or Cargo dependencies and features.
---

# Implement Rust in Coconsole

1. Read the root and any nearer `AGENTS.md`, the linked issue and its blockers, and the relevant specification, ADR, and crate boundary. Check `rust-toolchain.toml` and the affected package's Cargo configuration. The development toolchain does not establish the consumer MSRV. Do not start work from a paused stage.
2. Write down the behavior boundary that changes and the existing behavior that must stay intact. Use the smallest owning crate and the narrowest visibility. Preserve the declarative public API; do not add a manual alternative. Keep sync usable without Tokio and optional capabilities out of the base dependency graph.
3. Prefer borrowing or moving where it expresses ownership. Clone when independent ownership is intended, not just to silence a compiler error. Model mutually exclusive states with enums and expected failures with typed results. Avoid extra allocation, dependencies, generics, or helper layers without a concrete need. Follow the repository's unsafe and lint policy; do not silence diagnostics to make the diff pass.
4. For a behavior change, add a regression test that fails before the fix when practical. Test public behavior through the public entry point; for macro changes, cover compile-pass and compile-fail cases as appropriate. For a CLI surface that actually exists, check exit status, stdout and stderr independently. Cover affected feature combinations or OS behavior when the change crosses those boundaries.
5. Use `rust-verify` before handing off. Keep experiments isolated, and if the evidence contradicts the accepted API or architecture, raise it through the ADR process rather than changing the contract in passing.

Example: a previously accepted macro declaration stops compiling. Reproduce it in a compile-pass fixture and fix the generated path without changing the public declaration syntax. Do not turn an experimental fixture into a new runtime abstraction.
