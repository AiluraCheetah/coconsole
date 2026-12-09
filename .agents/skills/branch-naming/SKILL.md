---
name: branch-naming
description: "Trigger: create branch, name a branch, rename branch, branch for PR. Derive and validate the org branch name and fork head ref."
license: Apache-2.0
metadata:
  author: "ailuracollective"
  version: "1.1"
---

# Name a branch

## Activation Contract

Use when creating, renaming, resuming, or validating a branch/worktree branch.
Naming only — `pr-delivery` owns gating, draft, and verification.

## Hard Rules

- Local branch: `<type>/<slug>`, all lowercase. `<username>:<type>/<slug>`
  is GitHub fork head-ref notation, NOT a branch name — git forbids `:` in refnames.
- `<type>` = PR title type: filenames in `.github/PULL_REQUEST_TEMPLATE/`
  minus the default (contract `pr_title_to_branch`). Never invent a type.
- `breaking-change` has no branch type: use the change's conventional type;
  if unidentifiable, stop and report.
- `<slug>`: lowercase `[a-z0-9-]`, from issue/PR title, punctuation stripped,
  hyphens collapsed; shortest slug that identifies the change.
- Validate first: `git check-ref-format refs/heads/<branch>` must pass.
  Reuse an existing correct branch; never create silent variants.
- Fork username: from authenticated GitHub identity if available; never
  infer from `git config user.name`.

## Decision Gates

| Condition | Name form |
|---|---|
| Same-repo PR | `<type>/<slug>` |
| Fork PR | Head ref `<username>:<type>/<slug>` |
| `breaking-change` title | Underlying type, or stop |

## Execution Steps

1. Get title type; confirm against template filenames + contract taxonomy.
2. Slugify description from issue/PR title.
3. Compose `<type>/<slug>`; run `git check-ref-format refs/heads/<branch>`.
4. Create/switch, or reuse existing. Forks: report head ref (step 3 form
   with username prefix) — local branch never contains `:`.

## Output Contract

Report branch name, type source, slug source, validation result, and fork
head ref when applicable.

## References

- `.ailura/agents/organization-conventions.md` ## Pull requests.
- `.ailura/standards/contract.toml` `[taxonomy]`.
- `.github/PULL_REQUEST_TEMPLATE/` — canonical types.
- `.agents/skills/pr-delivery/SKILL.md` — consuming workflow.
