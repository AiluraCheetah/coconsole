# #200 Optional Tokio runtime integration (Stage 05.04)

Branch: SiddharthaGF/feat-issue-200-tokio. Delivery: ask-on-risk (default); forecast ~450 authored lines, one work-unit chain on this branch, no push/PR without user decision.
Test runner: cargo (pinned 1.100.1). Focused: `cargo test -p coconsole --features tokio --test tokio_runtime --locked`; full: AGENTS.md quality commands.

## Specs

- S1: "A synchronous build and application can operate without the Tokio dependency."
- S2: "Enabling async runtime support makes the Tokio integration available without changing the synchronous execution contract."
- S3: "The default Tokio runtime flavor for async applications is current_thread."
- S4: "Runtime creation, reuse and nested-runtime behavior are documented and covered by tests."
- S5: "Feature combinations are tested so optional runtime support does not leak into the sync-only build."
- S6 (constraint): "Tokio remains optional. Do not add a mandatory runtime or silently create nested runtimes."
- S7 (scope): "Gate Tokio integration behind the appropriate optional capability." / "Define the default async runtime flavor as current_thread." / "Specify runtime ownership and behavior when an application is invoked from an existing runtime."
- Assumption (marked): feature name `tokio` and entry points `run_tokio` on both application types, decided here because the issue leaves exact wiring open (references/architecture.md: "Exact feature names/wiring ... remain provisional"); multithread opt-in is #201 and out of scope.

## Tasks

- T1 [S1,S6,S7] route: inline (single dependent chain, no writer trigger) — facade Cargo: optional tokio dep + `tokio` feature (rt+time), update Cargo.lock; no default-feature change. Status: done.
- T2 [S2,S3,S4,S6] route: inline — `run_tokio` entries + internal `execute_root_tokio`/`execute_nested_tokio`: parse first (help/version need no runtime), reject when a Tokio handle is current (no nested runtime), else build `current_thread` runtime owned for the call and `block_on` the existing async path. Status: done. RED observed first (unresolved `execute_*_tokio` imports), then GREEN.
- T3 [S3,S4] route: inline — tests `tokio_runtime.rs`: handler observes `CurrentThread` flavor, creation via root+nested paths, nested-context refusal without polling the handler, help inside an existing runtime stays display-only, reuse path (`run_async` polled on caller's runtime) works. Status: done (6 tests).
- T4 [S4,S5] route: inline — docs (SPEC-13, crate-boundaries, rustdoc) and `scripts/check_architecture.py` guards (default/minimal trees contain no Tokio; `--features tokio` tree does). Status: done; `test_architecture.py` fixtures updated to the new guard signature.

## Log

- L1 (user, verbatim): "Implementa la issue 200"
- L2: Issue #200 verified: OPEN, `status:ready` (approval label per .github/workflows/policy.yml), `type:feature`, complexity:high; no blockers. #199 (05.03 caller-polled async) is CLOSED; #201 (multithread) is separate and out of scope.
- L3: Baseline: `run` sync runtime-free, `run_async` caller-polled, framework owns no runtime (crates/coconsole/src/application.rs, execution.rs). Design decision: parse-before-runtime so help/version never start a runtime (SPEC-13); inside an existing runtime `run_tokio` returns a general failure guiding to `run_async` (reuse = caller's runtime polls the future), never a nested `block_on`.
- L4: Evidence observed: `cargo test -p coconsole --features tokio --test tokio_runtime --locked` 6/6; full facade suite green with feature on and with `--no-default-features` (identical outcomes; the new target compiles to 0 tests without the feature); `cargo test --workspace --locked` green; clippy `-D warnings` green workspace and `-p coconsole --features tokio --all-targets`; `cargo fmt --all -- --check`, `git diff --check`, python unittests (10) and `check_architecture.py` green; minimal tree contains no Tokio, `tokio` tree does. One coherent work unit (~430 authored lines incl. tests/doc) exceeds the ~400 planning heuristic for a single behavior; kept together per tests-with-behavior rule. Risk: item 5 (new dependency, feature-gated) and item 3 (additive public feature/entry points + `__internal` exports).
- L5: Independent verification (gentle-ai-verify) over 45b56f8..969ada1: no blockers, S1-S7 MET (scratch-copy probes incl. guard mutation, flavor observation on root+nested, multi-thread outer-runtime refusal). Advisories adopted here: its ownership probes became `tokio_runtime_ownership.rs`, and the public wrappers gained downstream-binary coverage in `tokio_executable.rs` + `tests/fixtures/tokio-executable/` (same pattern as the sync executable fixture). Multi-thread refusal stays advisory-only: exercising it in-suite needs `rt-multi-thread`, which is #201 scope.
- L6: Parent spot-check caught a race in the new fixture test: two tests shared one per-pid target directory, so one test's cleanup removed the other's binaries. Fixed by fusing them into a single build-owning test (same shape as `executable_facade.rs`); stable across repeated runs.
- L7: Closed. Commits on `SiddharthaGF/feat-issue-200-tokio`: 969ada1 (feat), 6788edb (verifier probes adopted), f3e9d10 (fixture race fix). Independent verification passed S1-S7 with no blockers. Native RDD assess over 45b56f8..f3e9d10: high (item 5 escalated), consent granted by user, 3-lens review (risk/readability/reliability) approved with 8 non-blocking advisories recorded as later work; acknowledgement burned authority (lineage review-e3978996a7488f23). Boundary advanced to f3e9d10. Not pushed; PR/delivery remain user decisions. Risk: item 5 (new optional Tokio dependency) and item 3 (additive public feature/entry points).
