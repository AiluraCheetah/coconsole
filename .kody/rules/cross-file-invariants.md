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
<-> the steps in `.github/workflows/ci.yml`;
`rust-code-analysis.toml` thresholds <-> the threshold inputs in
`.github/workflows/ci.yml` (deliberately duplicated values; drift
is silent, so update both together);
`docs/specifications/` <-> `docs/decisions/` when a public contract
changes; `.github/CODEOWNERS` <-> repository permissions; required
status checks <-> workflow job names. A green linter is not verification.
