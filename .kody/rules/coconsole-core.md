---
title: "Core crate boundaries"
scope: "file"
path: ["crates/coconsole-core/**"]
severity_min: "low"
---

## Instructions

Parser- and runtime-neutral contracts only. Core depends on no internal
crate and must never acquire Clap, Tokio or the facade
(`docs/architecture/crate-boundaries.md`). Optional capabilities
(Tokio, JSON, configuration) stay optional; reserved feature wiring is
not an implementation.
