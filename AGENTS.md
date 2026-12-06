# AGENTS.md — instructions for agents working in this repository

Coconsole is a declarative Rust console framework in pre-implementation. This file is the baseline for agents working in the repository.

---

## Organization standards

**Mandatory; read before anything else.**

The conventions live in
[.ailura/agents/organization-conventions.md](.ailura/agents/organization-conventions.md), not here. Do
not paste or restate them: if a rule is not in that file, it is not an organisation rule.
If the file is missing, search the repository and record the path in § Additional
references; if it is nowhere, stop and say so. Standards apply unless this repository
documents an exception in § Repository-specific conventions with its reason.

---

## Defaults

Link these; do not restate them:

- [.ailura/agents/organization-conventions.md](.ailura/agents/organization-conventions.md) — mandatory.
- [.github/workflows/policy.yml](.github/workflows/policy.yml) — the gate; complete.
- [.ailura/standards/contract.toml](.ailura/standards/contract.toml) — the canonical issue and PR contract.
- [.ailura/standards/guides/issues.md](.ailura/standards/guides/issues.md),
  [.github/ISSUE_TEMPLATE/](.github/ISSUE_TEMPLATE/),
  [.github/PULL_REQUEST_TEMPLATE/](.github/PULL_REQUEST_TEMPLATE/),
  [.github/CODEOWNERS](.github/CODEOWNERS) — the standard artifacts.

The policy workflow is the only workflow introduced by this adoption. Rust CI is tracked separately in #9.

## Repository scope

This baseline applies to the whole repository. Keep work within the scope of the linked issue.

## Repository context

`references/` contains approved design inputs; `plan/` contains the staged work plan. There is no implementation or runnable entry point yet.

## Repository-specific conventions

The policy job reports in the check summary rather than posting a status comment, so it does not need a dedicated write credential. The input override is recorded in [.ailura/standards/overrides.toml](.ailura/standards/overrides.toml). Project-specific coding guidance remains in #10.

## Development instructions

There is nothing to build or run in this checkout. The Rust toolchain and local workflow are tracked in #6.

## Testing and validation

Run `git diff --check` before staging and `git diff --cached --check` before committing. Both are silent on success and identify whitespace errors on failure. The GitHub policy workflow is linked above.

## Git and pull requests

Follow the organization conventions linked above and the form selected by the PR title type.

## Documentation

Keep the design references and the execution plan distinct. Do not present illustrative APIs or unimplemented behavior as shipping features.

## Additional references

- [Design references](references/README.md): start here for the approved design and its precedence rules.
- [Project plan](plan/README.md): use this to locate the relevant stage and dependencies.
- [Standards adoption record](.ailura/standards/adoption.md): source revision and validation notes.

## Completion requirements

A repository's `AGENTS.md` is **valid** when every line below holds; this section is not
deleted when the file is completed.

- [ ] No unresolved template markers remain.
- [ ] The organisation conventions reference resolves, or its found path is recorded.
- [ ] Every linked file exists at the path given.
- [ ] Every section is true of this repository, with nothing left from the template.
- [ ] Every departure from the standards appears in § Repository-specific conventions
      with a reason.
- [ ] The commands in § Development instructions and § Testing and validation run here as
      written.

Check them by hand:

```sh
grep -n '[T]ODO' AGENTS.md                                    # expect no output
git ls-files --full-name | grep -E '(^|/)organization-conventions\.md$'
grep -oE '\]\([^)]+\)' AGENTS.md | tr -d ']()' | while read -r p; do
  [ -e "${p%%#*}" ] || echo "MISSING: $p"
done
```

The stage-level completion criteria live in the project plan.
