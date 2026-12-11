---
title: "Cargo manifests and dependency edges"
scope: "file"
path: ["**/Cargo.toml"]
severity_min: "low"
---

## Instructions

Workspace lints forbid `unsafe_code`, and deny `unused_must_use` and
`dbg_macro` (root `Cargo.toml`): do not relax them casually, and keep
lint exceptions narrow with a justification and a test. Adding or
changing an internal dependency edge edits the allowlist in
`docs/architecture/crate-boundaries.md` and the guard in
`scripts/check_architecture.py` in the same change — the checker, not
this review, is the enforcement.
