# Console facade (handler-injectable) — issue #13 / stage 06.04

Objective: implement the remaining delta of #13 on branch `AiluraCheetah/feat-console-facade-handler-injectable`. Delivery: work-unit commits on the feature branch, `ask-on-risk` (forecast >400 authored lines). Test runner: `cargo test --workspace --locked` plus the AGENTS.md quality commands.

## Specs

- S1: "Rename `#[console]` to `#[cli]` in macros and facade, with migration notes for existing composition files (breaking change)."
- S2: "Existing composition files fail with a migration diagnostic under the old attribute name, pass under `#[cli]`."
- S3: "A composed `Console` facade exists, injectable into handlers, owning streams/capabilities/rendering behind per-stream locks never held across an await (D33)." and "Decomposition behind the facade: streams, capability snapshot, renderer, redactor boundary, exit policy."
- S4: "Handler-injection compile-pass test"
- S5: "interleaved-write concurrency test proves per-stream locking without holding locks across await"
- S6: "No prompt provider type, trait, or Inquire dependency exists."

Assumptions (marked): renderer, redactor, and exit-policy behavior stay owned by substages 06.08/06.16/06.14; this feature decomposes streams and the capability snapshot behind the facade and reuses the existing text pipeline and error exit codes, adding no speculative boundary types. Handler injection reuses the existing frozen-service resolution (owned `Console` parameter), not a new macro source kind. The P1 rename record is discharged by the SPEC-16 amendment in T5.

## Tasks

- T1 | S1,S2 | inline | rename `#[console]` to `#[cli]`, keep `#[console]` only as an always-error migration diagnostic, update code usages
- T2 | S3 | inline | facade decomposition: shared inner, per-stream locks, `&self` methods, `Clone`, capability snapshot behind `Console`
- T3 | S4 | inline | handler-injection compile-pass test with owned `Console` parameter resolved from frozen services
- T4 | S5 | inline | interleaved-write concurrency test: stdout chunks stay contiguous, blocked stdout does not block stderr
- T5 | S1,S6 | inline | docs: SPEC-16 rename record (P1), commands.md example, plan 06.04 traceability, rustdoc migration notes; no prompt/Inquire additions

## Log

- L1 (user, verbatim): <https://github.com/ailuracollective/coconsole/issues/13>
- L2 (user, verbatim): abre pr
- L3 (user, verbatim): si
- Evidence: branch was identical to origin/main b209495 with no diff and no PR; issue #13 still `status:needs-review`, so no PR is opened by this work (maintainer must move it to `status:ready`). A `Console` facade already exists (06.01/06.03 slices, #35); only the delta above is implemented. Explorer map ses_d9c494394ffeaCuhfZgwc2OpLI: SPEC-16 core at docs/specifications/runtime-and-io.md:410-418; rename decided in design brief (D9/D52), not yet recorded in SPEC-16; `#[console]` usages are one test and one spec example.
- Decision: route is direct inline for all tasks (dependent units sharing files; no writer trigger). Test-first: observe RED before each implementation slice.
- T1 done, commit c4a9d02: RED was E0432 (`no cli in the root`); `#[cli]` implemented, `#[console]` kept only as an always-error migration stub. The `cli-migration` fixture pins message, line, and span exactly; the async globals test passes under `#[cli]`.
- T2-T4 done, commit c0e0ace: RED was 5 compile errors (`Clone`/`Sync`/snapshot missing). `Console` is now `Arc`-shared, `Clone + Send + Sync`, `&self` methods, per-role `Mutex` guards scoped inside each synchronous call, capability snapshot with first-boundary-wins. Handler injection reuses frozen services with an owned `Console` parameter (no macro change). Concurrency tests: interleaved writes stay contiguous under a yielding writer; a parked stdout write does not block stderr. `cargo test -p coconsole --locked` green.
- Scoped decision (logged): the single text pipeline keeps its process/captured sink binding; renderer/redactor/exit behavior stays with 06.08/06.16/the core error contract behind the facade. No prompt provider, trait, or Inquire dependency added (S6).
- T5 in progress: SPEC-16 amendment records the rename (P1), commands.md example, plan traceability, inventory paths.
- Verification (full AGENTS.md suite on the final tree): `cargo fmt --all -- --check` OK; `cargo clippy --workspace --all-targets --locked -- -D warnings` OK (after dropping needless `mut` in facade tests); `cargo check --workspace --locked` and `--no-default-features` OK; `cargo test --workspace --locked` OK (81 targets, 492 passed); `scripts/check_architecture.py` OK; python unittests OK (6); `python3 crates/coconsole-macros/tests/run-fixtures.py` PASS including `cli-migration`; `make check-md` OK; `git diff --check` OK.
- Next: maintainer moves #13 to `status:ready`; only then open the draft PR (pr-delivery gate). No PR opened by this work.
- PR #38 opened as draft from the fork (direct push denied); #13 was moved to `status:ready` by a maintainer. Kody (`ailura-kody[bot]`) reviewed with 4 Bug/medium threads; addressed in a follow-up commit: singleton `Arc<Console>` injection (shared locks across resolutions, factory built once), empty-snapshot contract documented on `with_streams`/`capability` and pinned by test, gated-writer waits bounded and gate released before asserting. Kody also rewrote the PR body, breaking template sections and failing the policy check; body restored from the `feat` template after push.
