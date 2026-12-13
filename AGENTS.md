# AGENTS.md — instructions for agents working in this repository

Coconsole is a declarative Rust console framework. This file is the baseline for
agents working in the repository.

## Organization standards

**Mandatory; read before anything else.**

The conventions live in
[.ailura/agents/organization-conventions.md](.ailura/agents/organization-conventions.md),
not here. Do not paste or restate them: if a rule is not in that file, it is not
an organisation rule. If the file is missing, search the repository and record
the path in § Additional references; if it is nowhere, stop and say so.
Standards apply unless this repository documents an exception in §
Repository-specific conventions with its reason.

---

## Additional references

- Organization conventions, found in this repository:
  [.ailura/agents/organization-conventions.md](.ailura/agents/organization-conventions.md).
- Upstream pr-delivery skill source:
  [Standards `09e589b`](https://github.com/ailuracollective/standards/blob/09e589b3066ad410516c3845b830c434c10f9b40/.agents/skills/pr-delivery/SKILL.md).
- Vendored skill provenance: `apollographql/skills@02e1fc5`, MIT license; see
  [rust-best-practices](.agents/skills/rust-best-practices/SKILL.md).
- Canonical Rust coding standard:
  [references/coding-standard.md](references/coding-standard.md) (patterns,
  error policy, enforcement classification).
- Stage-level completion criteria: [project plan](plan/README.md).

## Repository-specific conventions

None. Departures from the organization standards must be recorded here
with their reason, or in the
[standards overrides](.ailura/standards/overrides.toml) where that
mechanism applies.

## Defaults

- [Contribution policy](.github/workflows/policy.yml) and [Rust CI](docs/ci.md)
  run separately; reproduce Rust failures with
  [local quality checks](docs/quality.md).
- [The organization contract](.ailura/standards/contract.toml) and
  [conventions](.ailura/agents/organization-conventions.md) govern issues and
  PRs.
- [Install the pinned development toolchain](docs/development.md). The pinned
  toolchain is not the eventual consumer MSRV.

## Repository scope and architecture

Use the [normative specification](docs/specifications/README.md) for approved
requirements, the [ADRs](docs/decisions/README.md) for decisions and review
history, and the [stage plan](plan/README.md) for delivery order. For the
current task, check the linked GitHub issue, its blockers and acceptance
criteria before editing. Follow deeper instructions if a subdirectory adds them.
Normative specifications and ADRs bear requirements authority (Accepted ADRs
as recorded in the specification); the plan and linked issues track workflow
and delivery and do not override them — see
[Precedence](docs/specifications/README.md#precedence).

`crates/` contains seven Rust 2024 workspace packages plus
`coconsole-internal-tools`, a tooling crate excluded from the workspace. Use the
[crate graph](docs/architecture/crate-boundaries.md) to locate ownership before
adding dependencies. The public component API stays declarative; do not
introduce a parallel manual API or manual factories. Prefer normal Rust
ownership, lazy DI and separate sync/async paths. Keep optional capabilities
optional (no mandatory Tokio); do not introduce TUI, speculative abstractions
or unused capability scaffolds. Do not confuse reserved JSON feature wiring
with an implementation.

## Issue skill

- [issue-authoring](.agents/skills/issue-authoring/SKILL.md) for creating or
  editing GitHub issues that meet the org contract (template, type, sections,
  labels, `status:ready` requirements).

## PR delivery skill

- [pr-delivery](.agents/skills/pr-delivery/SKILL.md) for checking issue
  approval, preparing a PR, and verifying the current head's applicable checks.
- [branch-naming](.agents/skills/branch-naming/SKILL.md) for deriving and
  validating branch names and fork head refs.

## Rust agent skills

- [rust-best-practices](.agents/skills/rust-best-practices/SKILL.md) for writing
  and reviewing idiomatic Rust; detail in its
  `references/chapter_01.md`–`chapter_09.md`.
- Local verification lives in [docs/quality.md](docs/quality.md) and
  [docs/ci.md](docs/ci.md); run the commands in § Development and verification.

These skills do not replace the specification, ADRs, or repository checks.

## Development and verification

From the workspace root, after the documented toolchain setup:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p coconsole --all-targets --features json --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo check --workspace --locked
cargo test --workspace --locked
cargo check -p coconsole --no-default-features --locked
python -m unittest discover -s scripts -p "test_*.py"
python scripts/check_architecture.py
python3 scripts/check_test_organization.py --current-substage 00.08
git diff --check
```

Markdown prose is linted with [rumdl](https://rumdl.dev) as part of
`make lint`/`make check`; `make check-md` and `make check-rs` split
the Markdown and Rust halves, and `make check-md-full` gives the
full report including the MD013 baseline. Config
[.rumdl.toml](.rumdl.toml) excludes `.github/`, `.ailura/`, and the
vendored `.agents/skills/`; see [docs/quality.md](docs/quality.md)
and [docs/ci.md](docs/ci.md).

The Python command may be `python3` on some platforms. The `coconsole-cli`
developer binary reports that developer tooling is unavailable and exits
with failure; declarative commands are exercised through the library API
and the test suite. For behavior changes add acceptance-focused tests
where the behavior lives, including compile-pass/fail cases for macro surfaces
and feature/OS cases where applicable. Verify checks for the current commit;
distinguish any skipped, unavailable or pending check from a pass.

## Evidence, public changes and documentation

Treat example syntax as illustrative until it compiles in an approved fixture.
The [open evidence register](docs/specifications/open-evidence.md) identifies
pending experiments and decisions; keep POCs isolated from production code.
If a requirement is incomplete, look for its authoritative source and report
what is still missing instead of inventing a contract. If evidence contradicts
an approved decision or requires changing a public contract, preserve current
behavior until the proposed change is reviewed through the
[ADR process](docs/decisions/change-process.md).

Keep Rustdoc, user-facing behavior, and the corresponding specification
aligned. Link evidence in the PR, record any gaps, and leave implementation
outside the issue scope for separate work. Project-specific policy deviations
remain in the [standards overrides](.ailura/standards/overrides.toml); the
policy summary uses no separate write credential.

## Completion requirements

A repository's `AGENTS.md` is **valid** when every line below holds; this
section is not deleted when the file is completed.

- [x] No unresolved template markers remain.
- [x] The organisation conventions reference resolves, or its found path is
      recorded.
- [x] Every linked file exists at the path given.
- [x] Every section is true of this repository, with nothing left from the
      template.
- [x] Every departure from the standards appears in § Repository-specific
      conventions with a reason.
- [ ] The commands in § Development and verification run here as written.

Check them by hand:

```sh
grep -n '[T]ODO' AGENTS.md                                    # expect no output
git ls-files --full-name | grep -E '(^|/)organization-conventions\.md$'
grep -oE '\]\([^)]+\)' AGENTS.md | tr -d ']()' | while read -r p; do
  [ -e "${p%%#*}" ] || echo "MISSING: $p"
done
```
