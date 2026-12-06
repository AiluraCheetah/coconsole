# Organization conventions

Mandatory for every repository in `ailuracollective`. Each repository keeps a
copy at `.ailura/agents/organization-conventions.md`, and its `AGENTS.md` links here
instead of restating any of it.

These rules are shared across repositories. A repository's language, layout, build and
test commands belong in its `AGENTS.md`; a departure from a rule below is recorded there
with its reason. An exception nobody wrote down is not an exception.

## The standard is copied by hand

The shared standard originates in `ailuracollective/standards` and is copied into
each repository's `.github/`:

- `.ailura/standards/contract.toml` — the canonical issue and pull-request contract.
- `.ailura/standards/guides/issues.md` — how an issue is written.
- `.ailura/standards/labels.yml` — removed from this repository; label state is CLI-generated, not AI-managed.
- `.github/ISSUE_TEMPLATE/` — the issue forms.
- `.github/PULL_REQUEST_TEMPLATE/` — the pull-request forms.
- `.github/workflows/policy.yml` — the gate, with its inputs reconciled.
- `.github/CODEOWNERS` — who reviews what.

Copy this file to `.ailura/agents/organization-conventions.md`, and `templates/AGENTS.md`
from the origin to the repository root as `AGENTS.md`.

There is no sync mechanism. Editing the origin changes nothing elsewhere, and
copies drift by default. A change to a shared artifact is finished only when it
has been mirrored by hand into every adopting repository its author knows of. No
registry of adopters exists, so finding them is part of the change.

## Issues

Issues follow `.ailura/standards/guides/issues.md` — its types and title convention, its
core sections, and its writing principles — and are opened through the templates
in `.github/ISSUE_TEMPLATE/`. The standard's `config.yml` disables blank issues.

- One type per issue, matching the template's `title:` prefix.
- Every template applies `status:needs-review` itself, so an issue is never
  briefly unlabelled.
- Label state is CLI-generated, not AI-managed. Do not hand-edit or AI-generate label
  manifests as source-of-truth artifacts in this repository.

## Pull requests

- Titles follow Conventional Commits. The allowed types are the filenames of
  `.github/PULL_REQUEST_TEMPLATE/`, minus the default form.
- Branches are `<github-username>:<type>/<description>`, all lowercase. The type
  is the title type, except `breaking-change`, which is a pull request title type and
  a commit marker, not a branch type.
- The body follows the template for the title's type. Common headings are:
  `## Linked issue`, `## Summary`, `## Changes`, `## Verification`,
  `## Risk / compatibility` (optional), `## Migration` (optional). Optional means the
  template may leave the section out; a heading the template carries is required in the
  body.
- Link the issue with a closing keyword (`Closes #N`); the issue must carry
  `status:ready`.
- Apply exactly one `type:*` label. The title type and the label differ: several
  title types share a label.
- `## Verification` asks for evidence. Name only checks CI does not already run,
  and never a command the repository cannot run.
- Update documentation where public behavior or configuration changed. All CI checks
  pass. Conventional Commits: the title check reads the type, and the body check
  resolves the template from it.

## Labels

`.ailura/standards/labels.yml` is not part of this repository. Label state is CLI-generated,
not AI-managed.

- Every label is `family:name`: a single `:` separates the family from the
  member. A `/` in a label name is a leftover from the retired separator and is
  a defect, not a customization.
- The families: `type:`, `status:`, `complexity:`, `scope:`, `priority:`,
  `ai:`, and `release:`.
- `type:` is frozen at five members. A repository-specific concern uses an
  existing `type:*` label plus an `extensions` entry in its customization record;
  it does not add a `type:*` label.
- `complexity:` is canonical at four members: `complexity:low`,
  `complexity:medium`, `complexity:high`, and `complexity:unknown`. An issue
  carries at most one complexity label. `status:ready` requires exactly one
  complexity label; `complexity:unknown` is a valid classification while evidence
  is insufficient. Change the complexity label when evidence changes.
- `priority:` is canonical at four members: `priority:critical`, `priority:high`,
  `priority:medium`, and `priority:low`. It is an urgency axis, independent of
  `complexity:`; an issue carries at most one priority label.
- `ai:` is the automated-execution lane, not a human status. `ai:trigger` starts a
  run; the other members are the run's states, applied and advanced by the
  automation alone. An issue carries at most one `ai:` label at a time.
- Name only labels declared in the repository's label vocabulary and reconciled with
  the remote label set. GitHub drops an unknown label silently, without an error.

## Review

Changes land through a pull request, not a direct push to the default branch.
`.github/CODEOWNERS` assigns reviewers.

- The **last** matching pattern wins; ownership is not additive.
- Keep a catch-all: an unowned path skips the code-owner gate.
- CODEOWNERS binds only through branch protection or rulesets; GitHub silently skips a
  line it cannot parse and an owner without write access.
- Configured is not enforced: verify the repository and branch through the API.

## Customization

A repository that changes nothing is an exact copy. To deviate, copy
`.ailura/standards/overrides.example.toml` to `.ailura/standards/overrides.toml` and declare
each change. A `reason` is required on every override, drop and structural entry;
a level-3 deviation also records the issue that approved it. The example file's
header is the reference for the sections.

- It declares; it does not configure. No workflow reads it, including the gate.

## Documentation

- A change to public behavior or configuration updates the documentation in the
  same change.
- A generated changelog is not edited by hand.
- What "documented" means for a repository — a comment, a docstring, a page, a
  changelog entry — is declared in its `AGENTS.md`.

## Agent instructions

- An agent that opens a pull request opens it as a draft.
- Every repository has an `AGENTS.md` at its root. Agents read the nearest one
  above the file they are editing; the deeper file wins for the paths it covers.
- `AGENTS.md` links these conventions and does not restate them. If a rule is not
  in this file, it is not an organisation rule.
- Repository-specific rules, and every departure from these conventions, are
  recorded in `AGENTS.md` with a reason.

## Security and workflows

- Workflow permissions are minimal: each job declares only what it needs.
- A workflow that executes code from a pull-request head never receives secrets,
  and a policy check does not execute the code under review.
- Every workflow job sets `timeout-minutes`.
- Checkout sets `persist-credentials: false` unless credentials are required.
