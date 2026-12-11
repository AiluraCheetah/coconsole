---
title: "Pull request template contract"
scope: "file"
path: [".github/PULL_REQUEST_TEMPLATE/**"]
severity_min: "low"
---

## Instructions

The filenames are the allowed title types, except the default
`PULL_REQUEST_TEMPLATE.md`, read by `policy.yml` as `title-types`
(including `breaking-change`, which has no branch type of its own)
with `template-dir` pointing here and that file as the default
template. A new filename is also
a `policy.yml` edit, and `## Verification` asks for evidence, not
commands CI already runs.
