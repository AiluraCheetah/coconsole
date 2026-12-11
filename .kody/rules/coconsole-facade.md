---
title: "Declarative facade contracts"
scope: "file"
path: ["crates/coconsole/**"]
severity_min: "low"
---

## Instructions

The public declarative facade: annotated functions and explicit
composition only, no parallel manual API. The minimal facade must keep
building with `--no-default-features` (`ci.yml` checks and tests
it), Tokio is an opt-in feature and never a default requirement, and
sync minimum builds must not require Tokio. Normal edges may reach
core, container, config and macros only; dev edges may additionally
reach `coconsole-test-support` (dev-only leaf), per the allowlist.
