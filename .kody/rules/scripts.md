---
title: "Scripts standards"
scope: "file"
path: ["scripts/**"]
severity_min: "low"
---

## Instructions

Standard-library-only Python plus Cargo metadata: no runtime
dependency may enter through the checker. CI runs
`python3 -m unittest discover -s scripts -p "test_*.py"` and
`python3 scripts/check_architecture.py` in the `ci.yml` quality
job, so a new script without a test is unguarded.
