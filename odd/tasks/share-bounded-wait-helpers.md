# Share bounded-wait polling helpers across test targets (#307)

Objective: one shared bounded-wait implementation for in-repo test targets
with a single documented bound strategy; downstream-shaped fixtures keep
copies only where sharing is impossible, and say so.
Branch: test/share-bounded-wait-polling-helpers-across-t
Delivery strategy: ask-on-risk (default). Test runner: cargo test (locked),
python3 -m unittest discover -s scripts, python3 scripts/check_architecture.py.

## Specs

- S1: "One shared bounded-wait implementation serves the in-repo test targets, with a single documented bound strategy; downstream-shaped fixture crates keep copies only where sharing is architecturally impossible, and say so."
- S2: "Choose the sharing mechanism (e.g. the currently doc-only crates/coconsole-testing scaffold or another approved test-support home) and migrate in-repo test targets to it."
- S3: "In-repo test targets outside downstream-shaped fixtures call one shared helper (grep-verifiable single source)."
- S4: "No unbounded polling loop remains in migrated tests; timeouts fail with the shared diagnostic."
- S5: "Workspace test suite passes with default and Tokio features."
- S6: "Assess each downstream fixture copy explicitly: migrate, or record why the downstream shape forbids sharing."
- S7: "Preserve every test's current bound semantics or tighten them uniformly with rationale."
- S8 (user decision 2026-12-10): option 1 — a new zero-dependency leaf crate consumed only as a dev-dependency is the sharing mechanism. Assumption recorded: this reverses Alternative D's rejection in docs/designs/standardizing-tests-and-stage-08-testing-tools.md, so the ADR-22 amendment and SPEC-22 revision are written in T1 before any consumer migrates.

## Tasks

- T1 (S8, S2) inline parent: leaf crate coconsole-test-support (complete D10 + complete_immediately), workspace member, ADR-22 amendment, SPEC-22, crate-boundaries, architecture guard + guard tests, facade/container dev-dependencies. Status: done (leaf compiles, guard + python suites pass). Commit: 1e06ba0 (C1; RDD assess risk medium, review_due false under_budget, boundary stays 62429b3).
- T2 (S1, S3, S4, S7) delegated writer: facade integration tests (14 files) migrate to the leaf; pinning should_panic tests in async_execution.rs. Status: done by writer (70 default + 23 tokio tests pass incl. pinning tests). Commit: da05180 (C2; cumulative RDD assess risk medium, review_due false under_budget).
- T3 (S1, S3, S4, S6, S7) delegated writer: facade src unit tests (3 files), container integration tests (2 files) + pinning test, downstream fixture rationale comments (5 macro fixtures + signal-probe). Status: done by writer (34 lib + 13 + 6 container tests pass; parent spot-checks confirm exact surfaces, byte-identical poll helpers, comment placement fixed). Commit: facade src in da05180 (C2); container + fixtures in 4640ef3 (C3; cumulative RDD assess risk medium, review_due false under_budget). Note: the staged-rustfmt hook required formatting the touched macro fixture sources command.rs/service.rs (pre-existing unformatted lines; fixtures are not cargo-fmt targets); run-fixtures.py passes (PASS) after formatting.
- T4 (S5) inline parent: seam verification (fmt, focused + workspace + tokio tests, clippy, architecture guard, python suites, macro fixture driver), work-unit commits, RDD assess per commit. Status: done — fmt/clippy/checks/workspace+tokio suites/python/architecture/fixture-driver all pass; commits C1 1e06ba0, C2 da05180, C3 4640ef3, C4 this doc commit; RDD assess after every slice: risk medium, review_due false (under_budget), boundary stays 62429b3, native review not entered. Commit: C4 (this commit).

## Log

- L1 (2026-12-10, user verbatim): "Implementa 307"
- L2 (2026-12-10, user verbatim): "Que se puede hacer?"
- L3 (2026-12-10, user verbatim): "Go 1" — interpreted against the option list presented immediately before: option 1, new zero-dependency leaf crate as dev-dependency only.
- Mapping evidence (explorer handoff): 19 in-repo files define bounded-wait copies (3 facade src, 14 facade tests, 2 container tests); strategies D10 (10s deadline, 1ms sleep, "future did not complete within the block_on deadline"), S100 (fixed 100 polls), S1 (single poll immediacy assertions with per-site messages), U (unbounded yield_now loop). Downstream: 5 macro fixtures (S1) and signal-probe (park/unpark waker). No helpers in core/config/macros src, cli, testing.
- Decision (mechanism gate): coconsole-testing cannot serve internal crates (cyclic, guard-rejected reverse dev edge). Per-crate Layer A homes (approved design docs/designs/standardizing-tests-and-stage-08-testing-tools.md) yield one source per crate, not S3's single source; the user chose the leaf crate (S8), so T1 records the ADR-22 amendment first, including that Alternative D's revisit condition is overridden by this explicit decision for #307, and that the leaf carries a permanent zero-internal-dependency constraint and publish = false.
- Decision (bound strategy, S7): uniform D10 for complete (canonical body from crates/coconsole/tests/execution_context.rs) — U sites tighten from unbounded to the deadline diagnostic; S100 sites loosen wall-clock predictability from 100 polls to the deadline, gaining the shared diagnostic (rationale: S100 futures that need real async progress can exhaust 100 polls spuriously; the deadline is the dominant in-repo strategy). S1 sites keep single-poll immediacy semantics via complete_immediately(future, message) preserving each site's exact panic message; migrating S1 to D10 would loosen immediacy assertions. finally_hook_dispatch_probes' shorter message becomes the shared diagnostic (message-only change).
- Decision (untouched, with rationale): single-poll probe helpers that return Poll or use custom wakers (container registry poll_pending, async_singleton_wakeup_probe poll_with/poll_fn, local poll in async_execution files); already-bounded condition waits (recv_timeout sites, core 30s counting-waker spin); Tokio runtime block_on entry points; downstream fixture copies, now with rationale comments (S6).
- Seam evidence (2026-12-10, parent): cargo fmt --check, clippy --workspace --all-targets -D warnings, cargo check --workspace, cargo check -p coconsole --no-default-features, cargo test --workspace, cargo test -p coconsole --features tokio, python unittests (11), check_architecture.py, git diff --check all pass; spot-check re-ran cargo test -p coconsole --lib (34 passed). Grep: single leaf definitions of complete/complete_immediately; zero yield_now in migrated areas; remaining fn complete/block_on matches are pinning-test names, the downstream signal-probe, and block_on_tokio. Native assess (uncommitted, untracked excluded): risk medium, review_due false (under_budget); no high-risk item named, no independent verifier.
- Close (2026-12-10): C1 1e06ba0 (feat leaf + governance), C2 da05180 (facade migration), C3 4640ef3 (container + fixture comments), C4 this doc commit. S1-S8 covered as recorded per task; S5 verified by the full default + Tokio runs above. Push/PR remain human decisions; closing #307 follows the PR process (issue carries status:needs-review, so the maintainer review gate owns the ready transition).
- PR (2026-12-10): after the status:ready gate passed, branch renamed to contract form test/share-bounded-wait-polling-helpers-across-t, pushed same-repo, and draft PR #325 opened against main. Final head SHA re-verified locally (workspace and Tokio facade suites exit 0 before this doc-only amend). Rust CI and contribution policy skip drafts.
