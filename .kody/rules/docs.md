---
title: "Documentation consistency"
scope: "file"
path: ["docs/**"]
severity_min: "low"
---

## Instructions

A change to public behavior, configuration or a rule updates the
documentation in the same change. `specifications/` is normative,
`decisions/` records ADRs, `architecture/crate-boundaries.md` holds
the dependency allowlist, and `open-evidence.md` POCs stay isolated
from production code. Check that an edited invariant in `AGENTS.md`
is reflected here, and never treat example syntax as approved until
it compiles in a fixture.
