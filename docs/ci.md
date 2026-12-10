# Rust continuous integration

[Rust CI](../.github/workflows/rust-ci.yml) runs on pushes to `main` and on non-draft pull requests against `main` (`synchronize`/`ready_for_review` types; draft PRs run no Rust CI, and the separate Contribution policy also skips drafts). Both triggers carry a changed-path filter (`crates/**`, `Cargo.toml`/`Cargo.lock`, `rust-toolchain.toml`, `.github/workflows/**`, `scripts/**`), so a docs-only pull request runs no Rust CI. Docs-only changes are gated instead by [Markdown CI](../.github/workflows/markdown-ci.yml), which runs on `**/*.md`, `.rumdl.toml`, and itself.

| Check | Coverage |
| --- | --- |
| Rust quality | Formatting, strict Clippy, architecture fixtures, and exact downstream macro diagnostics on Linux |
| Rust build and test (linux/windows) | Pinned stable toolchain, locked workspace check and test with defaults, separate minimal facade check and test; the macOS matrix leg is currently commented out |
| Rust CI gate | Stable result that passes only if quality and the entire configured OS matrix pass |
| Markdown (rumdl) | `rumdl check` over all Markdown on Linux, for Markdown/config changes; MD013 line length is disabled until its baseline is calibrated in `.rumdl.toml` |

If a maintainer later configures required checks, select the stable
`Rust CI gate` check (after observing it on a real PR), not dynamic matrix
job names. Contribution policy continues in its own workflow. This change
does not enable branch protection or change rulesets. Forks that require
GitHub's permission to run must still receive that permission; GitHub's
authorization gate is not a path-filter outcome.

The workflow uses the [development toolchain file](../rust-toolchain.toml).
Default versus minimal checks distinguish feature sets (the reserved JSON
feature, optional Tokio integration) and the dependency graph; the parser,
DI, macro diagnostics, and async execution paths are exercised by the
workspace test suite and by the exact-diagnostic fixtures in the quality job. Use the documented
[local quality commands](quality.md) to reproduce failures. A Markdown
failure is reproduced with `make check-md`, the same gated command
CI runs; `make markdown-check` additionally reports the MD013
baseline locally.

The PR workflow runs with read-only contents access, no secrets for PR code,
and checkout credentials disabled. It has no publish/deploy jobs, uses no
cache, and sets per-job timeouts. Gate evaluation does not check out code or
request permissions.
