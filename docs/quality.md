# Local quality checks

Use the [pinned development toolchain](development.md) and Python 3.10 or
newer for the architecture checker. On systems where the executable is named
`python3`, substitute that name. The checker uses Cargo and Python's standard
library only; it is not a runtime dependency.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p coconsole --all-targets --features json --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo check --workspace --locked
cargo test --workspace --locked
python -m unittest discover -s scripts -p "test_*.py"
python scripts/check_architecture.py
```

## Makefile shortcuts

The root [`Makefile`](../Makefile) mirrors these commands for Unix-like
shells (including Git Bash on Windows). `make help` lists the targets;
`make verify` runs the full local gate: both feature sets, the script
tests, the architecture guard, the macro diagnostic fixtures, the
internal-tools tests, and `git diff --check`. Target names are
differentiated by scope: bare names are global (`make check` runs
every static check, `make fmt` applies both formatters), `-md` is
Markdown-only (`make check-md`), and `-rs` is Rust-only
(`make check-rs`). `make verify` is `make check` plus tests and
fixtures. CI does not use the
`Makefile`; it runs the same commands directly. This page and `AGENTS.md`
remain the source of truth — update the `Makefile` in the same change when
a documented command changes. If the Python executable has another name,
pass it explicitly, for example `make verify PYTHON=python`.

## Optional code metrics

Code metrics require `rust-code-analysis-cli` at the version pinned by
`tools/internal-tools`; install it with
`cargo install --locked rust-code-analysis-cli --version <pinned version>`:

```sh
make code-analysis
```

The target runs `scripts/run_code_analysis.py`, which loads
paths, excludes, and thresholds from
[`rust-code-analysis.toml`](../rust-code-analysis.toml), translates
them into CLI flags, and enforces the thresholds locally. The CI
job inputs in [`ci.yml`](../.github/workflows/ci.yml) mirror those
values — keep them in sync when calibrating.

The CI analysis job enforces these metrics as a quality gate
with per-file thresholds.

## Mutation testing

Mutation testing uses `cargo-mutants` at the version pinned by
`tools/internal-tools`; install it with
`cargo install --locked cargo-mutants --version <pinned version>`:

```sh
cargo mutants
```

`cargo mutants` writes results to `mutants.out/`, which is already
gitignored. Like the code-metrics gate, it stays out of `make verify`:
a full run mutates and re-tests the workspace per mutant, so it runs
on demand rather than as part of the standard gate.

## Semgrep

Static analysis uses Semgrep OSS at the version pinned in CI (1.189.0);
install it with `uv tool install semgrep==1.189.0` (or pipx, or the
`semgrep/semgrep:1.189.0` image):

```sh
make semgrep
```

The target mirrors the CI `semgrep` job exactly: local rules in
[`.semgrep.yml`](../.semgrep.yml) plus the `p/rust` registry ruleset, gated
at WARNING/ERROR severities with `--error` and metrics off. INFO audit
findings stay below the gate — for example `std::env::args_os` in the
facade's argv handling is a legitimate use, not a security decision. The
local rules forbid unsafe blocks outside reviewed sites (suppress only with
a `nosemgrep` comment next to the SAFETY justification), `dbg!`, and
`todo!()`/`unimplemented!()`. Like mutation testing, it stays out of
`make verify` locally; CI enforces it through the gate job.

## SonarQube

SonarQube runs locally only for now: there is no CI workflow and
no server instance yet, so nothing in CI contacts SonarQube.
Configuration lives in `[workspace.metadata.sonar]` in the root
`Cargo.toml` (`projectKey` `ailuracollective_coconsole`, sources
`crates/`, `target/` and macro-fixture exclusions), ready to
point at an instance when one exists. The scanner
auto-provisions its JRE under `~/.sonar/cache`.

Validate the resolved configuration locally without contacting
any server:

```sh
cargo install cargo-sonar-scanner --version 1.1.0 --locked
SONAR_HOST_URL=https://sonarqube.example.com SONAR_TOKEN=dummy make sonar-dry-run
```

The dry run prints each property and its origin (token masked).
If the installed binary fails to load `libssl` on your machine,
rebuild with `--features vendored-openssl`. A real local
analysis additionally needs `SONAR_HOST_URL` and `SONAR_TOKEN`
for an instance you control; `sonar-dry-run` stays out of
`make verify` and the CI gate.

## Downstream macro diagnostics

Optional Markdown lint and format (requires `uvx`, or a native `rumdl`
binary installed with `cargo install rumdl`):

```sh
make check-md
make fmt-md
make check-md-full
```

The [`.rumdl.toml`](../.rumdl.toml) config excludes `.github/`,
`.ailura/`, the vendored `.agents/skills/` tree, and the
release-please-generated `crates/*/CHANGELOG.md` files (regenerated
on every release, never edited by hand). MD013
line length (80 columns) is enforced like every other rule:
prose wraps via reflow (`rumdl fmt`), and code blocks are
exempt in the config because their lines cannot wrap without
changing copy-paste semantics. The `lint-md`/`check-md`
targets and the Markdown CI
([`ci.yml`](../.github/workflows/ci.yml)) run the full
check; `check-md-full` above is the same full report.

To reproduce the downstream macro diagnostic step, first fetch the pinned
workspace dependencies and then run the harness. The fixture builds are
offline and compare the compiler diagnostics and primary spans exactly.

```sh
cargo fetch --locked
python3 crates/coconsole-macros/tests/run-fixtures.py
```

The CI quality job runs formatting, linting, the architecture checks, and the
macro fixture harness; build/test jobs run across platforms. See the
[CI contract](ci.md) for triggers, expected jobs and required-check behavior.

## Test organization

Normative standard (Stage 00.08; design:
[standardizing tests](../docs/designs/standardizing-tests-and-stage-08-testing-tools.md);
catalog: [docs/testing/README.md](testing/README.md)). Categories and
canonical forms:

| Category | Location | Canonical form |
| --- | --- | --- |
| Inline unit tests | `crates/<crate>/src/` (`#[cfg(test)]`) | Colocated with the implementation; shared helpers only in the crate's `src/test_support.rs` inline home |
| Integration tests | `crates/<crate>/tests/` | One binary per cohesive file (or `tests/<area>/main.rs` with modules); shared helpers in `tests/common/mod.rs`, imported with `mod common;` |
| Macro UI fixtures | `crates/coconsole-macros/tests/fixtures/` | trybuild pass/fail snapshots in `tests/ui.rs`; per-case-feature specials stay in `run-fixtures.py` |
| Property/concurrency | Own integration files (`graph_properties.rs`, concurrency suites) | By-construction oracles; bounded waits via `coconsole-test-support` |
| Downstream/experiment fixtures | `crates/coconsole/tests/fixtures/`, `experiments/` | Driven packages, never scanned by the organization checker |

Support homes (one per compilation context): `tests/common/**` for
integration tests and `src/test_support.rs` for inline tests. The
dev-only leaf `coconsole-test-support` (ADR-22 amendment) is the
sanctioned cross-crate home for bounded waits, gates, stream buffers,
and call recording; per-crate homes hold crate-shaped helpers only.
No framework crate dev-depends on `coconsole-testing`.

Banned outside support homes (enforced by
`scripts/check_test_organization.py --current-substage 00.08`):
redeclarations of `TEST_LOCK` (at most one per crate),
module-level static counters/locks, `Gate`/`run_bounded`/reset helper
definitions (TO-LCK-01/TO-CNT-01/TO-HLP-01), identical helpers in both
homes of one crate (TO-DUP-01), and direct `coconsole::__internal`
imports in facade tests (TO-INT-01 — confined to
`crates/coconsole/tests/common/mod.rs`, with the ABI pin file
`internal_contract.rs` as the one seeded exception). Counter
classification is normative: per-test counters are function-local
statics; per-binary counters and locks live once in the support
module. The runner assumption is one process per test binary
(`cargo test` and nextest both isolate per binary); in-process tests
sharing process-wide state serialize on the support lock, and
process-global classes otherwise follow ADR-30. The checker is a
stdlib line/brace scan (not an AST): it is deterministic and its
limits are documented in `references/qa-toolchain.md`.

## Architecture and exceptions

The checker enforces the [crate allowlist](architecture/crate-boundaries.md)
using declared Cargo package names, including aliases, optional and target
edges and dependency kinds. It also checks effective core, minimal facade
and default facade trees independently. When changing an agreed boundary,
update the allowlist documentation, the checker and its fixtures together.
Optional paths require their own matrix entries.

Follow normal Rust error handling: propagate expected failures as typed
results and avoid ignoring fallible values. Workspace lints forbid unsafe
code and deny ignored must-use values and debugging macros. If evidence
ever requires unsafe, propose a reviewed architecture change and document
the invariant and tests first; do not relax the workspace lint casually.
Keep lint exceptions narrow, with a justification and a test when applicable.
Do not add blanket allows to hide unused/dead scaffolding.

Use Cargo dependency trees and code review to detect unused dependencies
before adding tools. Remove dead code and avoid public items that have no
supported consumer. Prefer idiomatic composition and small cohesive modules.
Review unusually large files, complex branching and repeated logic in PRs;
record examples and evaluate existing rustfmt, Clippy, Cargo and review
signals first. Do not introduce numerical limits or external complexity,
duplication or dependency-pruning tools until representative evidence shows a
useful threshold or gap. The one exception is the code-metrics gate in
`.github/workflows/ci.yml`: its per-file thresholds tighten
as files shrink, and a file splits rather than a threshold rises to let it
grow.

## QA toolchain tiers

The tiered QA system (feature matrix, property tests, dependency
policy, coverage and mutation baselines, fitness functions, and the
documented deferrals for semver checks, loom, fuzzing, and Miri) is
specified in [references/qa-toolchain.md](../references/qa-toolchain.md)
and wired in `.github/workflows/qa.yml`. Quick local equivalents:

```sh
cargo hack check -p coconsole --each-feature --locked
PROPTEST_CASES=4096 cargo test -p coconsole-container --locked --test graph_properties
cargo deny check
cargo strata check
cargo llvm-cov --workspace --summary-only --locked
cargo nextest run --workspace --locked   # doctests still need cargo test --doc
```

Tool versions are pinned at their install sites (workflow commands,
dev-dependencies, and `tools/internal-tools` for cargo-mutants).
Extended checks stay out of `make verify`; the weekly QA schedule
runs them informationally where that matters.

## References

- Code-metrics calibration: the per-file thresholds in
  `.github/workflows/ci.yml` derive from the measured
  distribution of this codebase (2026-12-08) and act as a ratchet; see the
  calibration note in that workflow before changing a value.
