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

- Rust quality/build for `crates/**`, manifests, the toolchain file, the
  cache definition (`ucache.toml`), or `scripts/**`.
- Code analysis for Rust sources or manifests.
- Semgrep for Rust sources, manifests, or Semgrep config (`.semgrep.yml`,
  `.semgrepignore`).
- Markdown for `**/*.md` or `.rumdl.toml`.
- Any workflow change runs all lanes.

Schedule and dispatch runs exercise every lane. Cargo dependencies and
build artifacts are cached through
[ucache](https://github.com/ailuracollective/ucache): the `quality` and
`build` jobs select named entries from the committed
[`ucache.toml`](../ucache.toml) (reference files `Cargo.lock` and
`rust-toolchain.toml`; cargo registry/git dirs and `target` except
`target/debug/incremental/**`), restored on PRs and saved only off-PR so
PR caches never seed `main`. Cache keys are
exact fingerprint matches only — there is no prefix fallback to an older
lockfile's entry, so a miss re-downloads and recompiles. The QA workflow
uses the same definition with split entries: per-tool entries for the
installed binaries in `~/.cargo/bin` (keyed independently of
`Cargo.lock`, so a lockfile change does not evict them), one shared
dependencies entry, and per-job `target` entries. This prototype (CI and
QA) is under same-commit measurement in #67; rollback is a plain workflow
revert.

| Check | Coverage |
| --- | --- |
| Rust quality | Formatting, strict Clippy, architecture fixtures, and exact downstream macro diagnostics on Linux |
| Rust build and test (linux/macos/windows) | Pinned stable toolchain, locked workspace test with defaults, separate minimal facade test on each platform |
| MSRV (1.91) | Locked all-features check of library/bin targets and library-target tests with Rust 1.91 on Linux, for Rust/manifest changes |
| Rust code analysis | Per-file code-metrics ratchet on Linux, for Rust source/manifest changes; thresholds live in `rust-code-analysis.toml`, mirrored as job inputs in `ci.yml` and enforced locally by `make code-analysis` |
| Semgrep | OSS scan with `.semgrep.yml` local rules plus the `p/rust` registry ruleset at WARNING/ERROR severities on Linux, for Rust/manifest/Semgrep-config changes; enforced locally by `make semgrep` |
| Markdown (rumdl) | `rumdl check` over all Markdown on Linux, for Markdown/config changes; MD013 enforces 80 columns via reflow (code blocks exempt in `.rumdl.toml`) |
| CI gate | Stable result that passes only if every applicable lane passes; lanes skipped for drafts or unchanged areas do not block |
| QA workflow ([qa.yml](../.github/workflows/qa.yml)) | Feature matrix (cargo-hack each-feature; powerset depth 2 on schedule), dependency policy (cargo-deny incl. advisories), and architecture strata rules (cargo-strata); an informational coverage job (llvm-cov report uploaded to Codecov, `continue-on-error`; the Codecov project status targets 90% coverage in [`codecov.yml`](../codecov.yml)) runs on every event, and scheduled nextest run plus doctests, scoped mutation baseline, and extended property cases are informational and never block pull requests. Tests on pull requests run only in the CI gate above (its `cargo test --workspace` includes doctests), so nextest is a weekly alternate-runner signal rather than a duplicate PR pass. See [the QA toolchain](../references/qa-toolchain.md) for tiers and rationale; required-check selection for these jobs is a repository-settings follow-up, so the stable gate above remains the branch-protection input |

Required checks select the stable `CI gate` check (after observing it on a
real PR), not dynamic matrix job names. Contribution policy runs in its own
workflow because it must not execute code under review. This workflow
does not enable branch protection or change rulesets. Forks that require
GitHub's permission to run must still receive that permission; GitHub's
authorization gate is not a path-filter outcome.

The workflow uses the [development toolchain file](../rust-toolchain.toml).
The MSRV job is the exception: it installs 1.91 explicitly and selects
it with `cargo +1.91`, overriding the toolchain file.
Default versus minimal checks distinguish feature sets (the JSON serializer
feature, optional Tokio integration) and the dependency graph; the parser, DI,
macro diagnostics, and async execution paths are exercised by the workspace test
suite and by the exact-diagnostic fixtures in the quality job. Use the
documented [local quality commands](quality.md) to reproduce failures. A
Markdown failure is reproduced with `make check-md`, the same gated command CI
runs; `make check-md-full` runs the same full check.

The separate [Portability](../.github/workflows/portability.yml) workflow runs
the experiment 01-15 multi-OS matrix on manual dispatch only; it is not part of
the gate. SonarQube analysis is local-only for now (no CI workflow, no server
instance yet); `make sonar-dry-run` validates the resolved configuration
locally without contacting any server. These workflows run with read-only
contents access, no secrets for PR code, and checkout credentials disabled. It
has no publish/deploy jobs, uses no cache, and sets per-job timeouts. Gate
evaluation does not check out code or request permissions.
