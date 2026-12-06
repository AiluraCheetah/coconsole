# GitHub Issue Standard

> **The canonical contract is [CONTRACT.yml](CONTRACT.yml).** This file is
> human-readable documentation of that contract. If this file and CONTRACT.yml
> disagree, CONTRACT.yml wins and this file is wrong.
>
> In the standards source repository, CI checks the templates against the contract
> with an internal validator that is not copied. A copy carries no validator: this
> file and the templates are reference only. What enforces anything in a repository
> is the workflow it installs — the issue triage action applies `status:needs-review`,
> and the pull-request policy requires the linked issue to carry `status:ready`.
> Issue bodies, template structure, and complexity labels are not machine-checked.

## Purpose

Every issue is the **task contract**: why the work exists, the observable outcome, what
is included, and how completion is recognized. Describe the desired result, not the
implementation, unless the implementation itself is a requirement.

## Canonical contract

The canonical issue contract is defined in [CONTRACT.yml](CONTRACT.yml). In
summary:

### Common sections (all types)

| Section             | Required | Purpose                                                                |
| ------------------- | -------- | ---------------------------------------------------------------------- |
| Context             | yes      | Why the work exists, with evidence when it materially affects the task |
| Goal                | yes      | The observable outcome required                                        |
| Scope               | yes      | What this issue includes                                               |
| Acceptance criteria | yes      | Observable conditions that establish completion                        |
| Non-goals           | no       | Only when an explicit boundary prevents ambiguity                      |
| Constraints         | no       | Only constraints that materially limit valid solutions                 |
| References          | no       | Links or paths to authoritative context                                |

Optional sections are conditional: an irrelevant section should be omitted, not
populated with "N/A".

### Type-specific deltas

These types add sections beyond the common contract:

- **Bug** (`fix:`): Observed behavior, Expected behavior, Reproduction
- **Spike** (`spike:`): Question, Deliverable

All other types use the common contract alone.

## Issue types

| Type          | Template            | `title:`          | Label                |
| ------------- | ------------------- | ----------------- | -------------------- |
| `feat`        | `feat.yml`          | `"feat: "`        | `type:feature`       |
| `fix`         | `bug.yml`           | `"fix: "`         | `type:bug`           |
| `improvement` | `improvement.yml`   | `"improvement: "` | `type:improvement`   |
| `chore`       | `maintenance.yml`   | `"chore: "`       | `type:task`          |
| `test`        | `test.yml`          | `"test: "`        | `type:task`          |
| `docs`        | `docs.yml`          | `"docs: "`        | `type:documentation` |
| `spike`       | `investigation.yml` | `"spike: "`       | `type:task`          |

Do not derive an issue type from the template filename: some filenames are
historical (`bug.yml`, `maintenance.yml`, `investigation.yml`).

## Complexity classification

Issues carry at most one canonical complexity label. An issue with
`status:ready` requires exactly one. Complexity expresses implementation
uncertainty and difficulty independent of effort estimates and AI providers.
Classification can change as evidence emerges.

| Label                | Meaning                                                                                 |
| -------------------- | --------------------------------------------------------------------------------------- |
| `complexity:low`     | Scope and approach are clear; implementation risk is low with no significant unknowns.  |
| `complexity:medium`  | Scope is understood, but work involves bounded design choices or limited coordination.  |
| `complexity:high`    | Scope or approach has significant unknowns, cross-cutting impact, or elevated risk.     |
| `complexity:unknown` | Evidence is insufficient to classify; use until evidence supports low, medium, or high. |

Change the label when evidence changes; never leave conflicting `complexity:*` labels.

## Writing principles

- Prefer outcomes over implementation steps.
- Keep issues understandable without a separate conversation.
- Make acceptance criteria observable and testable.
- Explicitly separate included and excluded work.
- Do not prescribe implementation unless the implementation itself is a requirement.
- Avoid unnecessary detail.
- Split unrelated work into separate issues.
- Link dependencies instead of duplicating their content.
- A path listed under References is a navigation hint unless the issue explicitly
  states that modifying that file is required.

## AI-agent contract

> Do not invent repository-specific facts. Inspect authoritative repository
> instructions and referenced files before implementation. If required
> information is still unavailable, state the uncertainty instead of guessing.

Treat the issue as facts, requirements (Goal, Acceptance criteria), constraints,
references, and open questions. Do not infer that a referenced file must change, that an
omitted section means "none", that an example is a required approach, or that missing
repository facts can be reconstructed from conventions.

## Migration

Existing issue bodies are not rewritten; only new issues use the current contract, and
old filenames stay as aliases. For complexity adoption, audit existing issues, especially
`status:ready`, and add exactly one `complexity:*`; use `complexity:unknown` when
evidence is thin, keep only the label the evidence supports, and expect no automatic
organization-wide relabeling.
