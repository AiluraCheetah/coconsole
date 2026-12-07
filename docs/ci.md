# Rust continuous integration

[Rust CI](../.github/workflows/rust-ci.yml) runs on pull requests against
`main` and on pushes to `main`. It intentionally has no changed-path filter:
docs-only pull requests run the same small scaffold checks, so a required
check is reported rather than perpetually expected. A draft is eligible for
Rust CI even when the separate Contribution policy skips it.

| Check | Coverage |
| --- | --- |
| Rust quality | Formatting, strict Clippy, architecture fixtures, and exact downstream macro diagnostics on Linux |
| Rust build and test (linux/windows/macos) | Pinned stable toolchain, locked workspace check and test with defaults, separate minimal facade check and test |
| Rust CI gate | Stable result that passes only if quality and the entire OS matrix pass |

If a maintainer later configures required checks, select the stable
`Rust CI gate` check (after observing it on a real PR), not dynamic matrix
job names. Contribution policy continues in its own workflow. This change
does not enable branch protection or change rulesets. Forks that require
GitHub's permission to run must still receive that permission; GitHub's
authorization gate is not a path-filter outcome.

The workflow uses the [development toolchain file](../rust-toolchain.toml).
Default versus minimal checks currently distinguish only the reserved JSON
feature and dependency graph; no serialization, parser, DI or async runtime is
exercised until those exist. Use the documented
[local quality commands](quality.md) to reproduce failures.

The PR workflow runs with read-only contents access, no secrets for PR code,
and checkout credentials disabled. It has no publish/deploy jobs, uses no
cache, and sets per-job timeouts. Gate evaluation does not check out code or
request permissions.
