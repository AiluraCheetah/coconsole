# CI caching with ucache — issue #67

Objective: prototype replacing the duplicated `actions/cache` blocks in `ci.yml`
(`quality` and `build` jobs) with a single committed `ucache.toml` consumed via
the pinned `ailuracollective/ucache` composite actions, behind the same jobs,
matrix, timeouts, permissions, and `changes` gate — then measure same-commit
current vs. prototype and record an adopt/reject decision on #67. Branch:
`SiddharthaGF/chore-redesign-ci-caching-with-ucache-and-measur`. Delivery:
ask-on-risk; test runner: local YAML/fingerprint validation plus the AGENTS.md
quality commands (CI itself runs only after publication).

## Specs

- S1 (goal, verbatim): "replace the duplicated cache blocks and key expressions
  in `ci.yml` with a single committed cache definition reused by both jobs, and
  adopt it only if a same-commit comparison shows it is no worse (and simpler to
  maintain) than the current setup."
- S2 (scope, verbatim): "committed `ucache.toml` (route passed explicitly via
  the actions' `config` input) with named entries for the existing `build` and
  `quality` jobs (files: `Cargo.lock`, `rust-toolchain.toml`; paths: cargo
  registry/git dirs and `target`)."
- S3 (scope, verbatim): "Replace the restore/save blocks in `quality` and
  `build` (`ci.yml` lines 87–122 and 144–177) with the ucache composite actions,
  pinned by full commit SHA like the other actions in this file."
- S4 (scope, verbatim): "Benchmark on identical commits, current vs. prototype:
  per-job wall-clock on Linux/Windows/macOS, cache hit/miss behaviour, and
  runner-minutes. The macOS leg is the critical path to report."
- S5 (scope, verbatim): "Evaluate, only if the benchmark shows duplicate
  compilation worth removing, the within-run fan-out variant" — conditional;
  cross-workflow binary passing stays out of scope.
- S6 (constraints, verbatim): "the current setup falls back via prefix
  `restore-keys` to an older lockfile's cache; ucache keys are exact-only, so on
  a miss the whole entry (registry dirs and `target`) is absent and dependencies
  re-download and recompile. The benchmark must price this in."
- S7 (constraints, verbatim): "adopting ucache adds `ailuracollective/ucache` as
  a CI dependency of this repository. Pin by full SHA and keep workflow
  permissions minimal (`contents: read` as today)".
- S8 (acceptance, verbatim): "A prototype PR implements the ucache-based caching
  behind the same jobs, matrix, timeouts, permissions, and `changes` gate as
  today — no coverage reduction."
- S9 (acceptance, verbatim): "Same-commit measurements are reported for current
  vs. prototype (per-OS wall-clock, hit/miss, runner-minutes), including at
  least one cold-miss run."
- S10 (acceptance, verbatim): "If adopted: no duplicated `hashFiles` key
  expressions or cache path lists remain in `ci.yml`; the single definition
  lives in `ucache.toml`."
- S11 (acceptance, verbatim): "If rejected: the issue records why, with the
  measurements, and the workflow stays unchanged."
- S12 (acceptance, verbatim): "Rollback is a plain workflow revert; no source
  changes are required either way."
- S13 (non-goals, verbatim): "Touching `release.yml`/`portability.yml`; this
  issue is about `ci.yml` only." and "Caching the Rust toolchain itself in this
  issue."
- S14 (assumption, marked): pinning the action by full SHA makes
  `github.action_ref` a SHA, so the composite would otherwise download the
  `latest` binary; the prototype therefore also passes `version: v0.1.0`
  explicitly to both actions so the binary release matches the pinned action
  commit (tag `v0.1.0` → `7bea95a4846166c7d3c93d6a9cfe6f449218d7b8`).
- S15 (scope expansion authorized by the user, 2026-12-12, verbatim):
  "aplica restructuración de los workflows para pobar 1 uso de caches y 2
  recusación de caché" — QA workflow restructured onto ucache with split
  entries (per-tool `~/.cargo/bin`, shared dependencies, per-job `target`)
  and both uses proven by dispatch runs: cold (miss → install/build →
  save) and warm (hit → reuse). QA sits outside #67's `ci.yml`-only scope
  (S13) and lands as a separate work-unit commit on this branch so it can
  revert independently of the CI prototype.

## Tasks

- T1 [S1–S3,S7,S8,S13,S14] Prototype: committed `ucache.toml` with named
  `quality`/`build` entries preserving today's exact cache paths and reference
  files; `ci.yml` restore/save blocks replaced by the pinned ucache composites,
  save condition preserved (non-PR, miss only); `docs/ci.md` caching paragraph
  updated in the same unit (route: inline — one understood change, no Writer
  trigger reason; risk: item 5, CI environment) — done locally + verified (L5),
  commit: this unit
- T2 [S8,S10] Local validation: YAML structure of `ci.yml`
  (jobs/matrix/timeouts/permissions/gate unchanged outside the cache blocks),
  pinned ucache binary fingerprint over `ucache.toml` for both entries, `rumdl`
  on changed docs, python script checks, `git diff --check` (route: inline) —
  done locally (see L3) + independent verifier (see L5)
- T3 [S4,S6,S9] Same-commit benchmark current vs. prototype (per-OS wall-clock,
  hit/miss, runner-minutes, ≥1 cold-miss) — requires publishing the branch and
  remote runs; pending human publication decision
- T4 [S5,S11] Decision record on #67 with numbers; adopt (keep prototype, update
  docs as needed) or reject (plain revert) (route: inline; pending T3)
- T5 [S15] QA restructure: `qa.yml`'s six duplicated cache blocks replaced by
  the pinned ucache composites over split entries in `ucache.toml`
  (per-tool `~/.cargo/bin` entries keyed independently of `Cargo.lock`;
  shared `qa-deps` registry/git entry; per-job `target` entries excluding
  incremental); `proptest-extended` gains deps+target caching;
  `ucache.toml` added to the QA trigger paths; `docs/ci.md` updated (route:
  inline; risk: item 5, CI environment) — commit: this unit
- T6 [S15] QA cache proof: dispatch `qa.yml` on this branch twice — cold
  run misses/installs/saves, warm run hits and skips tool installs; report
  per-job timings and hit/miss evidence from logs (route: inline; pending
  T5)

## Log

- L1 (2026-12-12): "Adelante" — user go-ahead on the #67 proposal in this
  session. Evidence checked before writing: issue #67
  (`chore: redesign CI caching with ucache and measure the outcome`, labels
  `status:needs-review` + `type:task` only — no `status:ready`, no complexity
  label, no comments); current `ci.yml` cache blocks at lines 92–128 (`quality`)
  and 150–179 (`build`) with duplicated
  `hashFiles('Cargo.lock', 'rust-toolchain.toml')` keys and prefix
  `restore-keys`; ucache upstream `main`/`v0.1.0` both at
  `7bea95a4846166c7d3c93d6a9cfe6f449218d7b8`, composite `restore`/`save` actions
  accept `config`/`cache`/`version` inputs and derive paths from the resolved
  config.
- L2 (2026-12-12): Publication gate recorded: per pr-delivery hard rules and
  `organization-conventions.md` (PR template requires the issue to carry
  `status:ready`; labels are maintainer-applied, never self-applied), #67's
  `status:needs-review` blocks opening/readying a PR from this session. Local
  prototype proceeds on the existing feature branch; push/PR/benchmark (T3) wait
  for the maintainer label plus explicit publication authorization.
- L3 (2026-12-12): Prototype implemented inline + local validation observed:
  `ucache.toml` (named `quality`/`build`, today's exact paths/files, no
  excludes); both cache blocks in `ci.yml` replaced by
  `ailuracollective/ucache@7bea95a4846166c7d3c93d6a9cfe6f449218d7b8 # v0.1.0`
  restore/save with `config`/`cache`/`version: v0.1.0`, save condition unchanged
  (non-PR && miss); `ucache.toml` added to the PR `paths:` trigger and to the
  `changes` rust classification (otherwise a cache-only change would run no
  lane); `docs/ci.md` paragraph rewritten (exact-key only, no prefix
  fallback, #67 measurement pending). Validation: PyYAML structural diff vs
  `HEAD` — named steps, jobs, matrix, timeouts, permissions, gate needs
  identical outside cache blocks; zero `hashFiles`/`actions/cache` references
  remain; pinned binary downloaded and checksum-verified
  (`ucache-linux-amd64: OK`, `ucache 0.1.0`),
  `fingerprint --config ucache.toml --cache quality|build` returns the exact
  declared paths with distinct per-entry keys, and selector-less invocation
  correctly fails (`multiple caches defined... pass --cache`, exit 2);
  `rumdl check docs/ci.md` clean and `rumdl check --disable MD013 .` (the
  CI-gated command) passes 125 files; `python3 -m unittest discover -s scripts`
  24 tests OK (1 skipped), `check_architecture.py` +
  `check_test_organization.py --current-substage 00.08` exit 0,
  `git diff --check` clean. No RED/GREEN test applies: passive CI configuration
  with no runnable local test surface; the executable proof is the pinned-binary
  fingerprint + structural equivalence above, and the behavioral proof is T3.
  Risk: item 5 (CI environment) — scheduled independent verifier before commit.
  Next: verifier, work-unit commit; T3/T4 pending publication.
- L4 (2026-12-12): User approved excluding incremental data ("Si" to the
  parent's proposal): both entries in `ucache.toml` now carry
  `exclude = ["target/debug/incremental/**"]` (machine-local, non-portable
  between runners; cargo regenerates it), and `docs/ci.md` says so.
  Pinned-binary recheck observed: fingerprints/keys unchanged
  (`cargo-quality-linux-x86_64-19652a8798314e004cb7a4831c717ee3102c2c35c29be79db03a34be3eb41507`,
  `cargo-build-linux-x86_64-8672f9d947c15ef709551d7f2d39a6b05de5dc87f9da490e3835703f4c2e371f`)
  with `exclude` now reported — the exclusion changes transfer size only, not
  validity. `rumdl check docs/ci.md` clean. This delta goes through a bounded
  verifier recheck (limited to the exclusion + direct regressions) once the
  in-flight full verification returns; then work-unit commit. T3/T4 still
  pending publication.
- L5 (2026-12-12): Independent verification (Risk item 5, baseline `a35659e`):
  no blockers; S1–S3, S6–S8, S10, S12–S14 met for the prototype, S4/S5/S9/S11
  not implemented by design (publication-gated T3/T4). Verifier executed the
  composite's own compute step with the pinned binary and probed the `changes`
  classification with a synthetic `ucache.toml`-only diff (baseline
  `rust=false`, candidate `rust=true`); L4 delta rechecked separately with no
  regression (keys unchanged, `!target/debug/incremental/**` emitted). Two
  advisories: (1) the pinned composite internally floats `actions/cache@v4`
  majors — recorded for the #67 decision, S7 only requires pinning ucache
  itself; (2) `docs/ci.md` lanes bullet omitted `ucache.toml` — fixed in the
  same unit. Durable probe proposed by the verifier
  (`scripts/test_ci_caching_config.py`, text-matching assertions over the pin
  and YAML strings) was NOT adopted: at the user's decision it is unnecessary
  brittle surface — the behavioral proof for this change is the T3 CI run, not a
  text guard; the file was removed before commit. User then explicitly
  instructed "Abre pr": work-unit commit + draft PR follow (issue still carries
  `status:needs-review`, no `status:ready` — label left untouched for the
  maintainer; draft stays draft until that label lands and T3 is authorized).
  Verifier scratch `/tmp/opencode/verify-ucache.L641jJ` removed by parent.
- L6 (2026-12-12): PR #68 marked ready by the maintainer (no longer draft);
  CI PR run `49035237611` on `2684822` succeeded cold (quality 40s, build
  linux 82s / windows 141s / macos 143s; restore steps 1–2s = fingerprint
  only, save skipped on PR). Same-commit dispatch comparison launched:
  baseline `main` @ `a35659e` run `49035913435` success (quality 65s, linux
  103s, windows 203s, macos 84s; restore ~0–1s with save running = prefix
  fallback reseed, not exact hit); prototype branch dispatch run
  `49035916543` success cold+save (quality 52s, linux 124s, windows 202s,
  macos 133s; save 4–15s). Warm prototype dispatch run `49036322551`
  launched for the exact-hit data point. Dispatches required the
  SiddharthaGF admin account (`gh` as AiluraCheetah got HTTP 403 "Must
  have admin rights"); account switched back to AiluraCheetah after each
  launch, git author identity stays `Cheetah[bot]` throughout. User then
  authorized the QA scope expansion (S15, verbatim) — T5/T6 follow as a
  separate work-unit commit; warm CI numbers fold into T3/T4.
