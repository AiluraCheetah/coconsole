# Issue #195 — Audit and consolidate Stage 05 implementation (Stage 05.20)

Branch: `chore/audit-and-consolidate-stage-05-implementation`, stacked on `feat/integrate-application-execution-and-lifecycle-outcomes` (#215, `a3c0815`), itself on `feat/support-consumer-owned-persistent-applications` (#214, `f1b7179`), on `main` base `b61bb2e`. PR creation on GitHub currently returns server 500s (GraphQL `createPullRequest` and REST `POST /pulls`, verified repeatedly during #214 delivery while reads and issue creation work); branches are pushed and PRs will be linked stacked once creation recovers, per user direction. Non-goal honored throughout: no remediation fixes are implemented in this issue — every actionable finding became its own issue (below) or, for #224, a reopened tracking issue.

## Dispositions per substage (evidence on the integrated stack head)

Audit method: GitHub state of every Stage 05 issue, merged-PR/log evidence per substage, the suites named in each SPEC verify line re-run in the quality matrix below, and a code sweep (TODO/FIXME in `crates/`: zero matches; supervisor/scheduler/queue types: none, only negation docs; production `unwrap`/`expect` in runtime crates: doc examples only, macro-crate invariants carry messages).

| Substage | Issue | Disposition | Evidence |
| --- | --- | --- | --- |
| 05.01 | #198 | pass | CLOSED COMPLETED; #217 merged; `application_composition` green |
| 05.02 | #111 | pass | CLOSED COMPLETED; `sync_execution` green; minimal (`--no-default-features`) test run exit 0 proves runtime-free sync. Historical note only: it closed still carrying `status:needs-review` (label hygiene, no code action) |
| 05.03 | #199 | pass | CLOSED COMPLETED; `async_execution` green, caller-polled (SPEC-13) |
| 05.04 | #200 | pass | CLOSED COMPLETED; #249 merged; `tokio_runtime` green |
| 05.05 | #201 | pass | CLOSED COMPLETED; #255 merged; `tokio_multithread` green |
| 05.06 | #202 | pass | CLOSED COMPLETED; #250 merged; mode-graph/async-resolution suites green |
| 05.07 | #203 | pass, follow-ups filed | CLOSED COMPLETED; #256 merged; `execution_context` green. Its recorded review advisories are now #305 (R4 phase asserts), #306 (R2-001 adapter drop), #307 (R2-002 helper duplication); R3-001/R3-004 re-verified no-action (suites green) |
| 05.08 | #204 | pass | CLOSED COMPLETED; #260 merged; descriptor suites green |
| 05.09 | #205 | pass | CLOSED COMPLETED; #263 merged; adapter suites green |
| 05.10 | #206 | pass | CLOSED COMPLETED; #264 merged; before-hook suites green |
| 05.11 | #207 | pass | CLOSED COMPLETED; #265 merged; after-hook suites green |
| 05.12 | #208 | pass | CLOSED COMPLETED; #266 merged; finally suites green |
| 05.13 | #209 | pass | CLOSED COMPLETED; #268 merged; secondary-reporting lib tests (sync + Tokio) green |
| 05.14 | #210 | pass | CLOSED COMPLETED (plan row was stale `pending`; corrected by this audit); `fast_paths` green + #215 help/version pins |
| 05.15 | #211 | pass | CLOSED COMPLETED; `cooperative_cancellation` + core lifecycle tests green |
| 05.16 | #212 | pass | CLOSED COMPLETED; #299 merged; live-signal suite 9/9 on Unix; Windows console path covered by unit/registration checks only (platform unavailable here) |
| 05.17 | #213 | pass | CLOSED COMPLETED; #301 merged; `graceful_shutdown` green |
| 05.18 | #214 | pass on stack head | Implemented on the base branch (`5ce8d32`/`f1b7179`), suite green; merge pending GitHub PR-creation recovery — stage cannot consolidate before it lands |
| 05.19 | #215 | pass on stack head | Implemented on the middle branch (`f34c7ed`/`a3c0815`), suite green; same merge caveat as 05.18 |
| 05.20 | #195 | this audit | Findings filed as #305–#312 plus #224 reopened (below); stage explicitly NOT consolidated while they remain unresolved |
| 05.21 | #224 | **fail → deferred** | CLOSED COMPLETED 2026-12-08 with only the plan pinning (#229) as evidence; no planned-execution code or spec contract exists (tree-wide grep). Reopened by this audit with evidence comment; it again tracks the substage |

Architecture compliance spot-verified: declarative-only public API (raw-handler root rejected by compile-fail doctest; generated descriptors are the only registration surface); sync/async separation with no hidden `block_on` on sync paths (minimal test run + architecture dependency-path check); optional runtime (Tokio only behind features; architecture script asserts core/minimal/default/tokio/tokio-multithread/signals paths); cooperative cancellation and consumer-owned loops only (no supervisor/scheduler/queue types — grep clean except negation docs).

## Quality matrix (exact commands, stack head before this audit's docs, 2026-12-10, Linux)

- `cargo fmt --all -- --check` — exit 0
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — pass
- `cargo clippy -p coconsole --all-targets --features signals --locked -- -D warnings` — pass
- `cargo clippy -p coconsole --all-targets --all-features --locked -- -D warnings` — **FAIL** (pre-existing): `too_many_arguments` (8/7) on `execute_nested_tokio`; filed as #310
- `cargo check --workspace --locked` — pass
- `cargo check -p coconsole --no-default-features --locked` — pass
- `cargo test --workspace --locked` — exit 0 (every suite ok)
- `cargo test -p coconsole --no-default-features --locked` — exit 0
- `cargo test -p coconsole --no-default-features --features signals --test signal_cancellation --locked` — 9 passed
- `cargo test -p coconsole --features tokio-multithread --test tokio_runtime --test tokio_multithread --test persistent_application --test lifecycle_integration --locked` — exit 0 (11+4+7+6)
- `cargo test -p coconsole --features tokio --lib --locked secondary_failure_reporting_tokio_tests` — 1 passed
- `python3 scripts/check_architecture.py` — passed
- `python3 -m unittest discover -s scripts -p "test_*.py"` — 10 OK

Unavailable coverage: Windows and macOS legs (Linux-only environment; live-signal tests are Unix-only by design and the Windows console-event path is covered by registration/unit checks per SPEC-14); the POC-04 output-commit platform matrix remains pending by its own trigger and was not run or claimed here.

## Findings filed (one bounded follow-up issue each)

- #305 `fix:` dispatch phase-transition asserts panic instead of typed errors (R4-DISPATCH-ASSERT; 6 assert sites verified still present) — type:bug, complexity:medium, priority:medium
- #306 `improvement:` split dispatch inputs per path; sync silently drops `async_adapter`, async has an unreachable else branch (R2-001) — type:improvement, medium/medium
- #307 `test:` share bounded-wait polling helpers across test targets (R2-002; ~20 copies inventoried) — type:task, medium/low
- #308 `improvement:` reconcile `CommandApplication::tokio_multithread` setter with SPEC-13 "neither composed type exposes a setter" (+ root asymmetry) — type:improvement, medium/medium
- #309 `improvement:` facade re-exports unused `LifecycleOutcome` (only core tests consume it) — type:improvement, low/low
- #310 `chore:` pass clippy with all features enabled — type:task, low/low
- #311 `docs:` align stale SPEC-13/SPEC-15 sentences with the integrated lifecycle — type:documentation, low/low
- #312 `test:` cover async global-binding failure through dispatch finalization (R3-003 remainder) — type:task, low/low
- #224 reopened (05.21 planned execution closed-completed without implementation evidence) with audit evidence comment; pre-existing labels left for triage re-review

All new issues carry `status:needs-review` (never self-promoted), exactly one `type:*` and one `complexity:*`, priority, the Stage 05 milestone, and links to #195 plus the affected substage issue(s). Plan traceability rows for 05.02/05.14 are corrected by this audit (stale `pending` states); 05.18/05.19 record the pending-merge caveat; 05.20 records this audit; 05.21 records fail→deferred.

## Stage verdict

**Not consolidated.** Implementation substages 05.01–05.19 verify pass on the stack head (05.18/05.19 pending only their PR merges, blocked by GitHub's PR-creation 500s), but remediation issues #305–#312 and reopened #224 are unresolved, POC-04/06.18 commit-order remains open, and #195 therefore stays open by its own acceptance criteria until those remediations land and are verified.

## Log

- L1: "Ok ahora un nueva aplicación sobre 215 para implementar 195" — interpreted as a new stacked branch over #215 (consistent with the stack setup); issue verified OPEN, `status:ready`, type:task (title `chore:`), complexity:unknown, priority:high. Branch `chore/audit-and-consolidate-stage-05-implementation` created on `a3c0815` and pushed.
- L2: Evidence gathered per the matrix above; issue creation verified working (#305 probe) while PR creation remains GitHub-500-blocked, so all findings were filed as issues immediately. Baseline for the audit tree: `a3c0815` (stack head before this branch's commits).
- L3: Stack linked on GitHub once PR creation recovered (drafts #313/#314/#315, then marked ready). #313 merged to `main` as squash `6622d41` (after #303); GitHub retargeted #314 to `main`, where it conflicted by reapplying the squashed #214 commits. Resolution prepared locally by rebasing with `--onto`: #215 onto `origin/main` (new tip `3df9d3d`; tree diff vs pre-rebase is exactly the #303 changes; workspace tests green) and this audit branch onto the new #215 tip (new tip `78b8d56` plus a docs refresh marking 05.18 merged in #313). Force-pushes were denied by the environment permission layer (twice, nothing executed), so both rebased branches await the pushes recorded in the delivery report; remote tips remain `a3c0815`/`03c11b4` until then.
