# Spike: Inventory of `__internal` call sites and Stage 05 signatures (issue #11)

Branch: `AiluraCheetah/spike-inventory-of-__internal-call-sites-and-sta`
Delivery: `ask-on-risk`; forecast ~450 authored lines (inventory doc
plus pin tests).
Test runner: `cargo test -p coconsole --locked` (focused) plus
workspace checks per `docs/quality.md`.

## Specs

- S1: "Which generated call sites, facade entry points, and Stage 05
  dispatch/execution signatures does the 06.02 migration touch, and what
  regression test pins each one?"
- S2: "A written inventory (files, symbols, generated call sites) plus
  regression tests pinning current behavior, recorded before migration."
- S3: References — `crates/coconsole-macros/src/console.rs`, the
  `__internal` module in `crates/coconsole/src/lib.rs`; D38.

## Tasks

- T1 (S1, S3): Written inventory at
  `docs/architecture/internal-contract-inventory.md` — inline, done.
- T2 (S2): Direct-by-name pin tests for ABI symbols with no by-name
  regression test, in `crates/coconsole/tests/internal_contract.rs` —
  inline, done (11 tests).
- T3 (S2): Verify — fmt, clippy, focused tests, markdown lint — inline,
  done: fmt check OK; clippy workspace `-D warnings` OK; workspace
  tests OK; `cargo check` workspace and `--no-default-features` OK;
  architecture script and python unittests OK; rumdl clean on both
  new docs; `git diff --check` OK.

## Log

- L1: User request verbatim: "<https://github.com/ailuracollective/coconsole/issues/11>"
- L2: Authorization: "Implementar spike" — full spike locally (inventory
  plus regression tests); maintainer label `status:ready` not self-applied
  (pr-delivery hard rules); no PR until checks pass on the exact SHA.
- L3: Explorer handoff received (ses_d9cc311e4ffeqYpTp7vmU8ikNY), then
  corrected by parent spot-check: `tests/text_output.rs` already pins
  `normalize_native_return`/`render_text` by direct `__internal` import,
  and `execute_root*`/`execute_nested*`/`Parser`/`ParseOutcome`/
  `TokioFlavor`/`SyncOutcome`/`generated_invocation_context`/
  `project_global_options`/`root_descriptor`/
  `validate_command_spellings`/`prepare_value_flag`/`bind_value_flag`
  are already referenced by name in integration tests. Real by-name gaps:
  `invoke_native`, `invoke_native_async`, `PreparedValueFlag` (type),
  `CommandSpellingCollision` (type), `generated_globals`, `take_globals`,
  `missing_service_registry`, `resolve_service_error`.
- L4: Route: direct inline for T1–T3 (single unit, no writer trigger).
  Test-first exception: characterization pins of current behavior (no
  behavior change), so RED is not applicable; tests must pass unchanged
  behavior and fail if the ABI changes.
- L5: Evidence: `internal_contract` 11/11 pass; workspace test suite
  all `ok`; clippy/fmt/rumdl/architecture checks pass (see T3).
  Risk: none (documentation plus characterization tests; no public
  behavior or shared code changes).
- L6: Work-unit commit `a3c8b81` (inventory + pin tests). Next:
  maintainer sets `status:ready` on #11, then draft PR per
  pr-delivery; no push/PR from the agent.
- L7: Native assess over `3e3f57c..HEAD` (committed-only): risk
  `medium`, `review_due=false` (`under_budget`, executable test
  change). No review started; boundary stays pending per RDD.
- L8: Draft PR #34 opened from fork branch
  `AiluraCheetah/test-internal-contract-inventory` (renamed from the
  Orca worktree branch for branch-naming compliance; pushed to the
  `AiluraCheetah` fork, upstream push denied 403). PR labels
  (`type:task`, `complexity:medium`) could not be applied:
  `AiluraCheetah` lacks upstream label permission. Checks on the
  draft head: Socket pending, policy/triage skipping. Maintainer
  next: set issue `status:ready`, apply the two PR labels, then
  mark PR ready and re-verify checks on that SHA.
- L9: Review feedback addressed after per-change approval: 7
  CodeRabbit Minor threads + 1 Kody Bug/medium thread, each
  independently verified against local code (export listing, table
  pipe, lifecycle emitted/facade-only split, erasure order, fixture
  alias coverage, collision fields, globals signature wording,
  async closure-evaluation pin). One consolidated commit follows
  this entry; focused tests, clippy, and rumdl re-run before push.
