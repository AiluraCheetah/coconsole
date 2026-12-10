# Rust continuous integration

[Rust CI](../.github/workflows/rust-ci.yml) runs on:

- Pushes to `main`.
- Non-draft pull requests against `main` with `synchronize` or
  `ready_for_review` types.

Draft pull requests run no Rust CI. The separate Contribution policy
workflow also skips drafts.

Both triggers carry a changed-path filter (`crates/**`,
`Cargo.toml`/`Cargo.lock`, `rust-toolchain.toml`, `.github/workflows/**`,
`scripts/**`). A docs-only pull request runs no Rust CI.

| Check | Coverage |
| --- | --- |
| Rust quality | Formatting, strict Clippy, architecture fixtures, and exact downstream macro diagnostics on Linux |
| Rust build and test (linux/windows) | Pinned stable toolchain, locked workspace check and test with defaults, separate minimal facade check and test; the macOS matrix leg is commented out |
| Rust CI gate | Stable result that passes only if quality and the entire configured OS matrix pass |

Required checks use the stable `Rust CI gate` check, not dynamic matrix
job names. The Contribution policy workflow runs separately. This workflow
does not enable branch protection or change rulesets. Forks that require
GitHub's permission to run must still receive that permission; GitHub's
authorization gate is not a path-filter outcome.

The workflow uses the [development toolchain file](../rust-toolchain.toml).
Default versus minimal checks distinguish feature sets (the reserved JSON
feature, optional Tokio integration) and the dependency graph; the parser,
DI, macro diagnostics, and async execution paths are exercised by the
workspace test suite and by the exact-diagnostic fixtures in the quality job. Use the documented
[local quality commands](quality.md) to reproduce failures.

The PR workflow runs with read-only contents access, no secrets for PR code,
and checkout credentials disabled. It has no publish/deploy jobs, uses no
cache, and sets per-job timeouts. Gate evaluation does not check out code or
request permissions.
