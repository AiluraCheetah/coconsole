---
title: "Declarative facade contracts"
scope: "file"
path: ["crates/coconsole/**"]
severity_min: "low"
---

## Instructions

The public declarative facade: annotated functions and explicit
composition only, no parallel manual API. The minimal facade must keep
building with `--no-default-features` (`rust-ci.yml` checks and tests
it), Tokio is an opt-in feature and never a default requirement, and
sync minimum builds must not require Tokio. Normal and dev edges may
reach core, container, config and macros only, per the allowlist.
