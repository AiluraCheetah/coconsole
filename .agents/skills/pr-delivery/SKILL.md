---
name: pr-delivery
description: "Trigger: deliver GitHub issue via PR, prepare draft PR, report PR ready. Gate approval, open exact draft, verify checks on current head SHA."
license: Apache-2.0
metadata:
  author: "ailuracollective"
  version: "2.1"
---

# Deliver an issue through a pull request

## Activation Contract

Use before accepting an issue, preparing a draft PR, or reporting PR ready.
Not for authoring the issue or merging (never without explicit authorization).

## Hard Rules

- Never guess the approval label; unreadable/ambiguous policy: stop, report.
- Stop if issue closed, in review, unapproved, contradictory, unreadable.
  Report before references/code/branch/PR. Never self-apply maintainer labels.
  Recheck after pauses and before publishing.
- Title, closing, template, labels: resolve from trusted base, never PR head.
  Never change approval to pass preflight.
- One PR per exact head/base. Write failure: stay draft, report, no retry PR.
- Verify current head SHA only; older passes are void. Never report complete
  with failed/missing/pending/inaccessible/undetermined applicable checks, or
  skips without explicit policy exception.
- Ready ≠ delivered.

## Decision Gates

| Condition | Action |
|---|---|
| Preflight exists | Run it; fix all findings together |
| Write fails | Stay draft; report blocker |
| New push | Re-verify new SHA |
| >~400 authored lines | Slice via `chained-pr` (below) |

## Execution Steps

1. **Gate.** Identify approval label + current labels; apply Hard Rules first.
2. **Materialize.** Record each normative reference's requirement; background
   separate. Inaccessible required reference/conflict: blocker, never guess.
3. **Draft.** Open/resume exact draft, link issue, correct type label; re-read
   remote metadata before leaving draft.
4. **Ready.** Only when authorized, metadata verified, preflight and
   draft-stage checks pass. Never wait in draft for post-transition checks.
5. **Own.** On current SHA verify all applicable checks, incl. non-required
   policy jobs. Fix metadata in PR, code/tests in scope; re-verify per push.

### Local org contract

Pointers only (canonical text wins; schema never restated here):

- Branch name/head ref: use `branch-naming` skill. Title, template,
  `Closes #N` + `status:ready`, exactly one `type:*` and one `complexity:*`,
  Verification naming only non-CI checks: organization-conventions.md
  ## Pull requests / ## Labels; schema: `.ailura/standards/contract.toml`.
  Declared labels only — GitHub drops unknown labels silently.
- CODEOWNERS: last-match-wins, binds only via branch protection; verify via API.
- Slicing via `chained-pr`: never its `size:exception` label (not in org taxonomy).

## Output Contract

Report PR, exact checked SHA, each check's state, transitions, blockers.
Complete only when all applicable checks pass on the current SHA.

## References

- `.ailura/agents/organization-conventions.md` — PR/label/review rules.
- `.ailura/standards/contract.toml` — schemas and taxonomy.
- `.github/workflows/policy.yml` — enforced policy gate.
- `.agents/skills/branch-naming/SKILL.md` — branch naming and fork head refs.
- Upstream pinned in AGENTS.md; port changes upstream first.
