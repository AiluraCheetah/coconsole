# Continuous integration

[CI](../.github/workflows/ci.yml) runs on:

- Pull requests against `main` (`synchronize`/`reopened`/`ready_for_review`
  types). Draft PRs run no jobs, and the separate Contribution policy also
  skips drafts.
- A weekly schedule.
- Manual dispatch.

Merged commits are not re-run on push, because the PR run already gated the
same SHA. A `changes` job classifies the diff and runs only the affected
lanes:

- Rust quality/build for `crates/**`, manifests, the toolchain file, or
  `scripts/**`.
- Code analysis for Rust sources or manifests.
- Markdown for `**/*.md` or `.rumdl.toml`.
- Any workflow change runs all lanes.

Schedule and dispatch runs exercise every lane. Cargo dependencies and
build artifacts are cached (restored on PRs, saved only off-PR so PR caches
never seed `main`).

| Check | Coverage |
| --- | --- |
| Rust quality | Formatting, strict Clippy, architecture fixtures, and exact downstream macro diagnostics on Linux |
| Rust build and test (linux/macos/windows) | Pinned stable toolchain, locked workspace check and test with defaults, separate minimal facade check and test on each platform |
| Rust code analysis | Per-file code-metrics ratchet on Linux, for Rust source/manifest changes; thresholds live in `rust-code-analysis.toml`, mirrored as job inputs in `ci.yml` and enforced locally by `make code-analysis` |
| Markdown (rumdl) | `rumdl check` over all Markdown on Linux, for Markdown/config changes; MD013 line length is disabled until its baseline is calibrated in `.rumdl.toml` |
| CI gate | Stable result that passes only if every applicable lane passes; lanes skipped for drafts or unchanged areas do not block |
| QA workflow ([qa.yml](../.github/workflows/qa.yml)) | Feature matrix (cargo-hack each-feature; powerset depth 2 on schedule), dependency policy (cargo-deny incl. advisories), architecture strata rules (cargo-strata), and a nextest run plus doctests on Linux; scheduled coverage, scoped mutation baseline, and extended property cases are informational and never block pull requests. See [the QA toolchain](../references/qa-toolchain.md) for tiers and rationale; required-check selection for these jobs is a repository-settings follow-up, so the stable gate above remains the branch-protection input |

Required checks select the stable `CI gate` check (after observing it on a
real PR), not dynamic matrix job names. Contribution policy runs in its own
workflow because it must not execute code under review. This workflow
does not enable branch protection or change rulesets. Forks that require
GitHub's permission to run must still receive that permission; GitHub's
authorization gate is not a path-filter outcome.

The workflow uses the [development toolchain file](../rust-toolchain.toml).
Default versus minimal checks distinguish feature sets (the JSON
serializer feature, optional Tokio integration) and the dependency graph; the parser,
DI, macro diagnostics, and async execution paths are exercised by the
workspace test suite and by the exact-diagnostic fixtures in the quality job. Use the documented
[local quality commands](quality.md) to reproduce failures. A Markdown
failure is reproduced with `make check-md`, the same gated command
CI runs; `make check-md-full` additionally reports the MD013
baseline locally.

The separate [Portability](../.github/workflows/portability.yml) workflow runs the experiment 01-15 multi-OS matrix on manual dispatch only; it is not part of the gate. These workflows run with read-only contents access, no secrets for PR code,
and checkout credentials disabled. It has no publish/deploy jobs, uses no
cache, and sets per-job timeouts. Gate evaluation does not check out code or
request permissions.
