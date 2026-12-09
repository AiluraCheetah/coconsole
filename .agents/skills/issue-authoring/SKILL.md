---
name: issue-authoring
description: "Trigger: create GitHub issue, edit issue, write issue, issue ready. Author org-contract issues: template, type, sections, complexity label."
license: Apache-2.0
metadata:
  author: "ailuracollective"
  version: "1.1"
---

# Author a GitHub issue

## Activation Contract

Use when creating/editing a GitHub issue to the org contract. Implementing it
is out of scope — `pr-delivery` owns the approval gate after creation.

## Hard Rules

- One type per issue, from the guide's type table (template → `title:` prefix
  → `type:*` label). Never derive type from template filename (`bug.yml` etc.
  are historical).
- Open via `.github/ISSUE_TEMPLATE/` (blank issues disabled). Creation applies
  `status:needs-review`; never briefly unlabelled.
- Required sections: Context, Goal, Scope, Acceptance criteria. Optional only
  when material; omit, never "N/A". Bug adds Observed/Expected/Reproduction;
  spike adds Question/Deliverable.
- Observable outcome, testable acceptance criteria. Result, not steps — unless
  implementation itself is the requirement.
- Exactly one `type:*` (frozen set, never invent); at most one `complexity:*`.
  `status:ready` needs exactly one — `complexity:unknown` while evidence thin.
  Declared labels only; unknown labels drop silently; no conflicting labels.
- Never self-promote to `status:ready`; triage promotes.

## Decision Gates

| Condition | Action |
|---|---|
| Type unclear | Classify from evidence or report; never guess |
| Required section/criterion missing | Stays `needs-review`; report gap |
| Sizing evidence thin | `complexity:unknown`; relabel when evidence emerges |
| Unrelated work bundled | Split issue; link, don't duplicate |

## Execution Steps

1. Read `.ailura/standards/guides/issues.md`.
2. Pick type → template → prefix → `type:*`; draft required sections (+ deltas).
3. Apply one `type:*`, one `complexity:*`; confirm `status:needs-review`, no
   conflicting labels.
4. Re-read the issue; confirm ready requirements (sections, observable
   criteria, exactly one `complexity:*`).

## Output Contract

Report issue URL, type/template, labels, sections present, and any gap
keeping it in `status:needs-review`.

## References

- `.ailura/standards/guides/issues.md` — types, sections, principles.
- `.ailura/agents/organization-conventions.md` ## Issues / ## Labels.
- `.ailura/standards/contract.toml` — canonical contract (guide's
  `CONTRACT.yml` link points here; no local validator).
- `.github/ISSUE_TEMPLATE/` — forms; blank issues disabled.
