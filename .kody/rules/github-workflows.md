---
title: "Workflow security contracts"
scope: "file"
path: [".github/workflows/**"]
severity_min: "low"
---

## Instructions

Every job sets `timeout-minutes` (the value is per job) and declares
only the permissions it needs. Checkout sets `persist-credentials: false`
unless credentials are required. A job that runs code from a
pull-request head must never receive secrets, and `policy.yml` must keep
checking out the base branch. Keep the Dependabot `skip-actors`
exemption in `policy.yml` as the contract owner; skipping the actor in
review does not replace it.
