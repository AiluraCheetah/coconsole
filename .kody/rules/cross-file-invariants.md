---
title: "Cross-file invariants"
scope: "pull-request"
severity_min: "medium"
---

## Instructions

Warn when a change edits one side of a documented cross-file invariant
without the other. The invariants are: `.github/PULL_REQUEST_TEMPLATE/`
filenames <-> `policy.yml`'s `title-types` and `type-labels`;
`docs/architecture/crate-boundaries.md` allowlist <->
`scripts/check_architecture.py` <-> internal edges in the `Cargo.toml`
files; the commands in `AGENTS.md` <-> `docs/quality.md` <-> `Makefile`
<-> the steps in `.github/workflows/rust-ci.yml`;
`rust-code-analysis.toml` <-> the thresholds in
`.github/workflows/rust-code-analysis.yml` (kept in sync on purpose,
and `scripts/test_code_analysis_gate.py` fails on drift);
`docs/specifications/` <-> `docs/decisions/` when a public contract
changes; `.github/CODEOWNERS` <-> repository permissions; required
status checks <-> workflow job names. A green linter is not verification.
