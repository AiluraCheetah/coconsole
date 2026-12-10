# #201 Declarative multithread Tokio opt-in (Stage 05.05)

Branch: SiddharthaGF/feat-issue-201. Delivery: ask-on-risk (default); forecast ~400 authored lines, one coherent work unit on this branch, no push/PR without user decision.
Test runner: cargo (pinned 1.100.1). Focused: `cargo test -p coconsole --features tokio-multithread --test tokio_multithread --locked`; full: AGENTS.md quality commands.

## Specs

- S1: "An application can opt into multithread execution through a declarative setting before invocation."
- S2: "Applications that do not opt in continue to use current_thread."
- S3: "The setting cannot be changed after execution has begun."
- S4: "Sync-only applications do not acquire a Tokio dependency because this option exists."
- S5: "Tests verify runtime flavor selection and relevant feature combinations."
- Constraint: "Do not add runtime mutation or make multithread execution the default."
- Assumption (marked): feature name `tokio-multithread` (`["tokio", "tokio/rt-multi-thread"]`) and draft builder `Application::tokio_multithread()`, decided here because the issue leaves exact wiring open (references/architecture.md: exact feature names/wiring remain provisional; #200 precedent).

## Tasks

- T1 [S1,S4,S5] route: inline — facade Cargo: `tokio-multithread` feature alongside `tokio`; no default-feature change; sync/minimal trees stay Tokio-free. Status: done.
- T2 [S1,S2] route: inline — `TokioFlavor` internal tag + flavor-aware runtime build in execution (nested refusal unchanged; requesting multithread without the feature fails instead of silently downgrading); `execute_root_tokio` reads flavor from the composed root, `execute_nested_tokio` takes the flavor. Status: done.
- T3 [S1,S2,S3] route: inline — `Application::tokio_multithread()` draft builder (`#[cfg(feature = "tokio-multithread")]`) carried immutably into `RootApplication`/`CommandApplication`; no setter exists on composed types; `run_tokio` rustdoc updated. Status: done.
- T4 [S1,S2,S3,S5] route: inline — tests `tokio_multithread.rs` (root+nested flavor, default still current_thread, nested refusal without polling, help display-only, timers, sync leaf) plus a downstream fixture binary on the public `run_tokio`. Status: done.
- T5 [S4,S5] route: inline — SPEC-13, crate-boundaries docs and `scripts/check_architecture.py` guard (incl. python tests) for the new feature/tree. Status: done.

## Log

- L1 (user, verbatim): "Implementa la issue 201"
- L2: Issue #201 verified: OPEN, `status:ready`, `type:feature`, complexity:high, priority:low; blocked-by #200 is satisfied (#249 merged `current_thread` integration). SPEC-13 already prescribes the behavior; exact feature/builder names are the marked assumption above.
- L3: RED observed first (`cargo test -p coconsole --features tokio-multithread --test tokio_multithread`: feature missing), then GREEN. Evidence: tokio_multithread 8/8; tokio_runtime 7/7 (incl. no-silent-downgrade probe under `tokio` only) and ownership 6/6 under `--features tokio`; downstream `tokio_executable` 1/1 (new `MultiThread` bin); facade `--no-default-features` suite green; doctests 8/8 under `tokio-multithread` (incl. compile-fail draft-only check); workspace fmt/clippy/check/test green (clippy also `-p coconsole` under `tokio`, `tokio-multithread`, `--no-default-features`); python unittests 10/10; `check_architecture.py` green; minimal tree resolves no Tokio. Risk: item 3 (additive public builder/feature + `__internal` signature) and item 5 (new Tokio feature wiring).
- L4: Independent verification (gentle-ai-verify) over 4a5d04a..bbacac2: no blockers, S1-S5 MET (own probes incl. baseline byte-identical outputs over 30 captures, E0599 setter probes on both composed types, public-API bins, no-downgrade under `tokio` only). Its durable probes were adopted as `tokio_multithread_contract.rs` (3/3). Parent scratch cleanup done (verifier scratch removed by parent).
- L5: Closed. Commits on `SiddharthaGF/feat-issue-201`: bbacac2 (feat), f6c1846 (verifier probes). Native RDD assess over 4a5d04a..f6c1846: high (item 5 escalated), consent granted by user, 3-lens review (risk/readability/reliability) approved with 5 non-blocking advisories recorded as later work (params-struct readability, python kwargs, public nested-multithread downstream coverage, plain-tokio fixture config, CommandApplication compile-fail probe); acknowledgement burned authority (lineage review-c648c43056c0a7e7). Boundary advanced to f6c1846. Not pushed; PR/delivery remain user decisions. Risk: item 3 (additive public builder/feature + `__internal` signature) and item 5 (new Tokio feature wiring).
