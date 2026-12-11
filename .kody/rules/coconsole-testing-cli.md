---
title: "Testing and CLI dependency direction"
scope: "file"
path: ["crates/coconsole-testing/**", "crates/coconsole-cli/**"]
severity_min: "low"
---

## Instructions

The normal dependency graph reachable from the public facade must
never include testing or CLI. Testing reaches the facade and core;
the CLI scaffolding crate reaches the facade (and testing as a dev
dependency) and has no consumer runtime role. Do not add an edge
from a lower crate back to these.
