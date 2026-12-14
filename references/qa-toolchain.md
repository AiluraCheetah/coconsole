# QA toolchain

Status: implemented for the layers marked adopted below; deferred items
name their concrete blocker and adoption trigger. This document is the
record required by the QA-toolchain task: tool rationale, fitness
functions, tier policy, measured baselines, and remaining gaps.
Framework-internal QA (this document) is distinct from the
consumer-facing testing tools planned in `plan/08` stage 08, except
that `coconsole-testing` remains the published downstream API home.

## Principles

- Development dependencies and CI tooling only; no new production
  dependencies were added by this toolchain (dev-dependencies:
  `trybuild`, `proptest`).
- Tokio stays optional; every adopted check runs the no-Tokio build.
- Expensive or unbounded checks are scheduled or targeted, never
  mandatory per pull request.
- Coverage has a fixed project target of 90% in Codecov
  (`codecov.yml`, `threshold: 0%`); no mutation threshold gate exists
  until a baseline exists. Baselines below are measurements.
- Version pins live where the tool is installed: workflow install
  commands, `tools/internal-tools` (cargo-mutants), dev-dependencies.

## Adopted tools

| Tool | Version (pin) | License | MSRV of tool | Tier | Decision evidence |
| --- | --- | --- | --- | --- | --- |
| cargo-hack | 0.6.48 (workflow install) | Apache-2.0 OR MIT | 1.85 | PR: `--each-feature`; scheduled: `--feature-powerset --depth 2` | Active (Dec 2026 releases, taiki-e). Facade has 4 optional features (json, signals, tokio, tokio-multithread) on an empty default set, so each-feature is 7 cheap checks (~5s locally). |
| trybuild | =1.0.127 (dev-dep, macros) | MIT OR Apache-2.0 | 1.88 (dev only) | PR via `cargo test` | Adopted earlier for the 26 standard UI fixtures; per-case-feature specials remain in `run-fixtures.py`. Exact pin: the MSRV-aware resolver otherwise selects 1.0.86, which does not compile against the locked serde split. |
| proptest | =1.11.0 (dev-dep, container) | MIT OR Apache-2.0 | 1.85 (1.11 line; 1.12 needs 1.88) | PR: default cases; scheduled: `PROPTEST_CASES=4096` | Graph properties in `tests/graph_properties.rs`: acyclic-by-construction validates Ok, chain+back-edge reports a closed cycle path, repeated validation is deterministic. Seeded regressions persist next to the test. |
| cargo-nextest | 0.9.152 (workflow install) | Apache-2.0 OR MIT | 1.91 (binary tool) | Scheduled/dispatch in `qa.yml` | Locally verified on core+container (165 tests) and macros UI tests. Nextest does not run doctests; the job keeps a separate `cargo test --doc` step. The multi-OS CI gate in `ci.yml` is unchanged. PR-tier execution was retired (Dec 2026): it duplicated the CI gate's workspace test pass (including doctests) and dominated PR wall time, so the alternate-runner signal now runs weekly only. |
| cargo-deny | 0.22.3 (workflow install) | MIT OR Apache-2.0 | 1.95 (binary tool) | PR: full `cargo deny check` | Policy in `deny.toml`: all-features graph, licenses exactly as encountered, crates.io sources only. Adoption immediately found and fixed 3 RustSec advisories in `serde_json` 1.0.144 (lock updated to 1.0.157; advisories pass). |
| cargo-llvm-cov | 0.9.4 (workflow install) | Apache-2.0 OR MIT | 1.87 (binary tool) | PR + scheduled, informational | Needs the `llvm-tools-preview` rustup component. Baseline below; the project coverage target is fixed at 90% in `codecov.yml`. |
| Codecov upload | `codecov-action` v5 (SHA-pinned in `qa.yml`) | MIT (action) | n/a | PR + scheduled, informational | The coverage job uploads the `coverage.lcov` produced above on every event, following the organization pattern (`ailuracollective/nestjs-hono-adapter`); token from the `CODECOV_TOKEN` secret. The job is `continue-on-error`, so even an upload failure never blocks a pull request; the Codecov project status itself requires 90% coverage with `threshold: 0%` (see `codecov.yml`). |
| cargo-mutants | 27.1.0 (pinned by `tools/internal-tools`) | MIT | 1.88 (binary tool) | Scheduled, informational (`continue-on-error`) | Scoped baseline below. Full-workspace runs mutate and retest per mutant and stay out of the PR gate, per `docs/quality.md`. |
| cargo-strata | 0.5.2 (exact `--version =0.5.2` in workflow; `tools/internal-tools` pin) | MIT | 1.85 | PR: `cargo strata check` | Young, single-maintainer tool (first release Oct 2026) adopted scoped: owns the crate-edge matrix for non-optional edges and the source forbids (Box::leak, module-direction tokens, `sync_only` call sites). POC parity on this repo: clean pass, injected normal/dev-edge and forbid violations detected with file:line. Known gaps kept in the Python checker: optional edges (not judged by strata 0.5.2's resolved graph — verified by negative test), feature definitions, resolved per-feature trees, core-contract funnel, package-set equality, and QA crates in build deps (the README-documented `external_build` key is rejected by the 0.5.2 binary). Revisit full replacement when strata judges optional edges. |

Existing controls retained: rustfmt, Clippy (`-D warnings`,
signals-bridge pass), the architecture checker, macro fixture
harnesses, rust-code-analysis metrics ratchet, rumdl, and the
multi-OS build/test matrix in `ci.yml`.

## Deferred tools (blocker + adoption trigger)

- **cargo-semver-checks (0.52.0) / cargo-public-api (0.53.0)** —
  Deferred. Every workspace crate is version `0.0.0` with no published
  release, so there is no baseline to compare against; pre-1.0 breaking
  changes are also not yet contract violations. Trigger: first
  crates.io publication. Plan: release workflow runs
  `cargo semver-checks check-release` against the published baseline
  (informational for 0.x, gating from 1.0), and evaluate
  `cargo-public-api` snapshots only if baseline-root comparison proves
  awkward across the workspace. Intentional breaks go through an
  allowlist entry in the release PR, not a silent snapshot update.
- **loom (0.7.3)** — Rejected for now. Modelable as-is: the
  `Mutex`/`Condvar`/`AtomicU64` state machines in
  `registry/singleton_slot` (sync path) and `registry/wait_edges`.
  Blockers: thread-local attempt/depth stacks
  (`wait_edges/attempt.rs`, `depth_guard.rs`), stored-`Waker` waiter
  queues with `poll_fn`, `ThreadId` ownership, and pointer identity in
  the slot. The task forbids rewriting production synchronization
  solely to accommodate loom. Plan: first extract attempt context from
  thread-locals behind an internal abstraction (its own architecture
  change), then `cfg(loom)` type aliases for the sync path with
  scheduled model tests.
- **cargo-fuzz (0.13.2)** — Deferred: needs nightly + libFuzzer; only
  stable toolchains are pinned here. Designed targets when adopted:
  core pure boundaries first (`CommandName` token rules, spelling and
  input-collision validators, exit-code ranges over arbitrary bytes),
  then parser `Scope` validation via a crate-internal harness
  (the public parser needs a built application). Corpus: minimal
  committed seeds per target under `fuzz/corpus/<target>/`, nightly
  scheduled CI (60s per target, informational), never in the PR gate.
- **Miri** — Deferred: needs nightly. The workspace forbids `unsafe`
  (one confined Windows VT site behind `cfg(windows)`, which Linux
  Miri would not exercise anyway). Revisit with the nightly adoption
  that fuzzing would require.

## Architecture fitness functions

Implemented in `scripts/check_architecture.py` (with unit fixtures in
`scripts/test_architecture.py`); all run in the existing quality job.

| Decision | Verification | Status |
| --- | --- | --- |
| Crate dependency boundaries | Checker allowlist over `cargo metadata` (normal/build/dev, aliases, optionality) | Fully verified |
| Optional Tokio / feature gating | Checker resolved trees (core/minimal/default/tokio/multithread/signals/json) + cargo-hack matrix | Fully verified |
| Facade core-contract funnel | Checker import scan (`lib.rs`/`core_contracts.rs` only) | Fully verified |
| No `Box::leak` in production code | cargo-strata `[[forbid]]` pattern with `lint_skip_cfg_test`; one precise exempt for the unit-test hit in `descriptor.rs` | Fully verified (strata) |
| Execution does not depend on the application model | cargo-strata forbid on `RootApplication`/`CommandApplication` under `src/execution` | Fully verified (strata) |
| Graph does not depend on the frozen registry type | cargo-strata forbid on `FrozenServices` under `src/registry/graph` | Fully verified (strata) |
| Generated sync builder must not filter hooks | cargo-strata forbid on the `sync_only` token under `coconsole-macros/src` | Fully verified (strata) |
| QA crates stay out of production deps | Checker metadata scan over normal/build edges (strata's allow lists judge workspace crates, and its layer `deny_normal` matches member edges only — verified in review); dev edges remain the sanctioned place | Fully verified (checker) |
| Optional dependency edges follow the allowlist | Checker metadata scan over declared optional deps (strata judges resolved edges only) | Fully verified (checker) |
| Declarative-only public API / no parallel manual API | trybuild pass/fail fixtures, compile-fail doctests on manual registration, doc(hidden) generated-code surface | Partially — intent is also enforced by review and the deferred API snapshots |
| Registry freezing is one-way | Compile-fail doctest (`FrozenServices` has no `register`) + lifecycle tests | Fully verified |
| Circular dependencies are detected with exact paths | Unit graph tests + proptest cycle property | Fully verified |
| Deterministic validation/resolution | proptest determinism property over arbitrary declared graphs | Fully verified for validation; resolution determinism covered by existing concurrent-resolution tests (partial) |
| Explicit replacement of duplicates | `service_replacement` behavioral suite (atomicity, precedence) | Fully verified |
| Constructor cancellation recovery | Lifecycle and signal-cancellation suites | Partially — loom modeling deferred (above) |
| Console/Commands separation | core-contract funnel + module boundary checks | Partially — separation is conventional within the facade crate |

## Test classification

- **Unit** (`src` test modules): pure contracts, state machines.
- **Integration** (`tests/*.rs`): public API behavior per crate.
- **UI / compile-time** (`coconsole-macros/tests/ui.rs` via trybuild):
  pass/fail macro expansions with blessed diagnostics.
- **Fixture specials** (`run-fixtures.py`): per-case features/aliases
  that trybuild's single configuration cannot express.
- **Property** (`graph_properties.rs`): generated declared graphs with
  by-construction oracles; failures persist as regression seeds.
- **Doc** tests: runnable and `compile_fail` contract examples
  (run under `cargo test --doc`; nextest does not execute them).

## CI tiers

`ci.yml` remains the stable required gate (fmt, clippy, architecture
guard, macro fixtures, multi-OS build matrix, code-analysis ratchet,
markdown). `qa.yml` adds, without modifying that gate:

- **Pull request**: feature matrix (cargo-hack `--each-feature`),
  dependency policy (`cargo deny check` incl. advisories,
  cached DB), and the informational coverage job (`cargo llvm-cov`
  report uploaded to Codecov; `continue-on-error`, never blocks,
  also runs on schedule/dispatch). Until these checks are selected in repository
  settings, they are policy-mandatory but not
  branch-protection-required. Tests run only in the CI gate, whose
  `cargo test --workspace` already includes doctests.
- **Scheduled (weekly) / dispatch**: feature powerset depth 2,
  scoped mutation baseline (informational, `continue-on-error`),
  proptest with 4096 cases, nextest workspace run + doctests.
- **Release**: when the first publish happens, add the
  semver-checks baseline comparison and the full feature powerset as
  release gates (see Deferred). No release job exists yet because
  there is nothing published to validate against.

## Feature-matrix policy

Every PR: `cargo hack check -p coconsole --each-feature` (default set
is empty, so this is no-features + each single feature + all-features).
Weekly: `--feature-powerset --depth 2`. Full powerset is reconsidered
only if a feature-interaction defect class appears; the portability
experiment matrix remains a manual multi-OS probe, not a gate.

## Mutation policy and baseline

Scoped baseline (2026-12, `cargo-mutants 27.1.0`):

- `coconsole-core/src/error.rs`: 18 mutants — 13 caught, 5 unviable
  (all `Default::default()` replacements on types without `Default`),
  0 missed, 0 timeouts. Viable-file score 13/13; this is a per-file
  baseline, not a workspace score.
- Scheduled targets: the same file plus
  `coconsole-container/src/registry/errors.rs`. Survivors anywhere are
  triaged as missing-test vs equivalent vs intentional before any
  threshold is proposed. No arbitrary score gate.

## Coverage baseline and interpretation

`cargo llvm-cov -p coconsole-core -p coconsole-container
--summary-only` (one-off, 2026-12): **lines 90.47%, functions 82.49%,
regions 89.58%** (4850 lines, 611 functions). Caveats: per-crate
invocations understate cross-crate coverage (e.g. core
`lifecycle/hooks.rs` reads 0% here because it is exercised through
facade tests), and coverage is not correctness evidence. Every run
(pull request, scheduled, dispatch) publishes the summary and lcov
artifact and uploads the report to Codecov. The Codecov project
status target is fixed at 90% with `threshold: 0%` in `codecov.yml`.
The upload
needs the repository activated at codecov.io with the
`CODECOV_TOKEN` secret set (or tokenless uploads enabled for this
public repository).

## Known gaps

- No published baseline for API-compatibility checking (above).
- Loom modeling, fuzzing, and Miri await a nightly policy decision.
- Full feature powerset (depth > 2) is not run anywhere.
- `cargo-public-api` snapshots are not yet generated; API surface
  review remains diff-based until the first release.
- QA workflow checks are not yet branch-protection-required; that is
  a repository-settings change for maintainers.
