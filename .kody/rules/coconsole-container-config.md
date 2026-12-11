---
title: "Container and config crate boundaries"
scope: "file"
path: ["crates/coconsole-container/**", "crates/coconsole-config/**"]
severity_min: "low"
---

## Instructions

Each may depend on `coconsole-core` only as a normal dependency.
Container may additionally dev-depend on `coconsole-test-support`
(dev-only leaf, per the allowlist); config has no dev edge.
Container is the service registry and graph validation with no
command dispatch; config is typed configuration and TOML load/store
with no CLI parsing and no Clap dependency. An unlisted internal
edge is forbidden in every target and feature combination.
