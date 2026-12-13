# Issue #30 — Stage 06 consolidation and audit (Stage 06.19)

Objective: verify the integrated Stage 06 against its gates, compiled examples,
and a recorded performance baseline; file every actionable finding as its own
remediation issue. Branch: `AiluraCheetah/chore-consolidation-and-audit` at
`6f31c7f`. Delivery strategy: `ask-on-risk`. Test runner:
`cargo test --workspace --locked` plus the slice suites named per substage.
Non-goal: no remediation fixes are implemented in this issue — every actionable
finding becomes its own issue (Stage 05 audit precedent,
`odd/tasks/stage-05-audit.md`).

## Specs

- S1 — Goal (#30): "The integrated stage is verified against its gates, compiled
  examples build, the pipeline performance baseline is recorded, and every
  actionable finding becomes its own remediation issue."
- S2 — Scope (#30): "Verify each slice gate against integrated code (including
  the manual macOS evidence records, D41)." / "Compiled-examples check across
  the new public surface." / "Performance baseline measurement for the output
  pipeline; numeric limits are not invented here (measured here, budgeted in
  Stage 11)." / "Audit for dead, duplicated, parallel, or non-compliant code."
- S3 — Acceptance criteria (#30): "Per-substage disposition
  (pass/partial/fail/deferred) with evidence." / "Every finding has a separate
  remediation issue in `status:needs-review`." / "Stage completion is claimed
  only after this audit's findings are tracked."
- S4 — Dependencies (#30): "Blocked by: 06.01-06.18 (all parents)."

## Tasks

- T1 Quality and slice-gate matrix on the integrated tree (S2) — inline — done
  (see Audit results)
- T2 Compiled-examples check across the Stage 06 public surface (S2) — inline —
  done
- T3 Output-pipeline performance baseline measurement (S2) — inline — done
  (pipeline coverage gap filed as #87)
- T4 Dead/duplicated/parallel/non-compliant code sweep (S2) — inline — done
- T5 Per-substage dispositions, plan corrections, remediation issues filed (S3)
  — inline — done (#84–#89)

## Audit results

Dispositions per substage (evidence on integrated tree `6f31c7f`, 2026-12-13):

| Substage | Issue | Disposition | Evidence |
| --- | --- | --- | --- |
| 06.01 | #9 | pass | `console_streams` green (36 cases, `--features json` gate re-run) |
| 06.02 | #10 | pass | Single internal pipeline implemented and shared by process/captured entry points; SPEC-17 records "adds no public output interface" by design, streams wired via 06.04. Plan row's `partial` is stale traceability, corrected by this audit — no code gap |
| 06.03 | #12 | pass | `console_streams` + `coconsole-test-support` harness green |
| 06.04 | #13 | pass | `console_streams`, `console_handler_injection`, `cli-migration` fixture green |
| 06.05 | #14 | pass | Text routing in `console_streams`; machine cells via 06.13 in `machine_output` |
| 06.06 | #15 | pass | `console_streams` capability cases green |
| 06.07 | #16 | pass | `cargo check --target x86_64-pc-windows-gnu -p coconsole --locked` re-run by this audit, exit 0 |
| 06.08 | #17 | pass | `command_output` (7) + native-returns fixtures green |
| 06.09 | #18 | pass | `command_output_trait` (7) green in default, `json`, and `--no-default-features` configurations |
| 06.10 | #19 | pass | Derive cases in `command_output_trait`; macro fixtures pass |
| 06.11 | #20 | partial | Implemented (`machine_output` 45 cases green); governing ADR-28 still Proposed → #86 |
| 06.12 | #22 | partial | Implemented; same ADR-28 status → #86 |
| 06.13 | #23 | partial | Implemented; same ADR-28 status → #86 |
| 06.14 | #24 | pass | `text_output` Slice D rows + core unit tests green |
| 06.15 | #25 | partial | Caller-flag cell implemented (`noninteractive` 9 cases green); machine-mode cell remaining per SPEC-16 → #85. Plan row corrected (`- pending` was stale) |
| 06.16 | #26 | pass | Typed-secret boundary at normalization pinned in `machine_output`; raw-string bypass documented (D22). Plan row corrected (`- pending` was stale) |
| 06.17 | #27 | deferred | Synthetic matrix + Unix real-pipe green; no macOS manual evidence record in tree (D41 pending in ADR-32/SPEC-17) → #88 |
| 06.18 | #28 | pass | `commit_ordering` green in workspace suite |
| 06.19 | #30 | pass (this audit) | Findings #84–#89 tracked in `status:needs-review`; Stage 06 completion is **not** claimed while they remain unresolved |

Quality matrix (exact commands, integrated tree before this audit's docs,
2026-12-13, Linux):

- `cargo fmt --all -- --check` — exit 0
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — pass
- `cargo clippy -p coconsole --all-targets --features json --locked -- -D warnings`
  — pass
- `cargo clippy -p coconsole --all-targets --features signals --locked -- -D warnings`
  — pass
- `cargo clippy -p coconsole --all-targets --no-default-features --locked -- -D warnings`
  — pass
- `cargo clippy -p coconsole --all-targets --all-features --locked -- -D warnings`
  — **FAIL** (exit 101): `map_or` simplification at
  `crates/coconsole/src/execution/tree.rs:195` → #89
- `cargo check --workspace --locked` — pass
- `cargo check -p coconsole --no-default-features --locked` — pass
- `cargo check --target x86_64-pc-windows-gnu -p coconsole --locked` — pass
- `cargo test --workspace --locked` — exit 0 (no failures; default features)
- Slice gates (`--features json`): `console_streams` 36, `text_output` 15,
  `command_output` 7, `command_output_trait` 7, `machine_output` 45,
  `noninteractive` 9 — all pass
- `python3 crates/coconsole-macros/tests/run-fixtures.py` — PASS
- `python3 -m unittest discover -s scripts -p "test_*.py"` — 25 OK (1 skipped)
- `python3 scripts/check_architecture.py` — passed
- `git diff --check` — clean (re-run at close)

Unavailable coverage: macOS and Windows runtime legs (Linux-only environment;
Windows verified by `cargo check` for the gnu target only, no execution);
06.17 real-pipe macOS evidence absent per D41 → #88.

Compiled examples (T2): `cargo check -p coconsole --features json --example
getting_started --locked` pass; `cargo check -p coconsole-testing --example
complex_cli --locked` pass; workspace doctests pass within `cargo test`.
No compiled example exercises `Console`/`Secret` directly — noted, not filed:
doctests cover `secret.rs` and the `console_streams`/`noninteractive` suites
pin those surfaces.

Performance baseline (T3), `cargo bench -p coconsole-testing --bench
machine_render --locked`, this host, 2026-12-13 (mean ns/op, owned document
path only — full-pipeline coverage gap → #87; no limits invented):

- `build_render_0s_0d`: 341 ns/op over 20000 iterations
- `build_render_1s_0d`: 615 ns/op over 20000 iterations
- `build_render_10s_0d`: 2292 ns/op over 20000 iterations
- `build_render_100s_0d`: 14740 ns/op over 2000 iterations
- `build_render_long_message_8k`: 15941 ns/op over 2000 iterations
- `render_prebuilt_10s_10d`: 2811 ns/op over 20000 iterations

Full-pipeline addendum (#87, 2026-12-12): the same bench now also
prices the pipeline end to end — parse, dispatch (handler/hooks),
normalize, render, and write into the captured in-memory sinks —
through the public captured entry
(`try_run_with_args[_and_output_mode]`), with the same
primary/secondary/message shapes as the owned-document cases.
Handler and hook bodies are trivial; the long-message handler
builds its 8 KiB error per invocation. Single run,
`cargo bench -p coconsole-testing --bench machine_render --locked`,
2026-12-12, this host (WSL2 Linux 6.18.58.1, AMD Ryzen 5 7535HS,
rustc 1.100.1; reruns on this host varied materially — local signal
only, no limits):

- Owned-document cases, same run: `render_prebuilt_10s_10d` 1639,
  `build_render_0s_0d` 289, `build_render_1s_0d` 399,
  `build_render_10s_0d` 2035, `build_render_100s_0d` 12619 (2000
  iterations), `build_render_long_message_8k` 12863 (2000)
- `pipeline_machine_0s_0d`: 2062 ns/op over 20000 iterations
- `pipeline_machine_1s_0d`: 2463 ns/op over 20000 iterations
- `pipeline_machine_10s_0d`: 4240 ns/op over 20000 iterations
- `pipeline_machine_0s_10d`: 4267 ns/op over 20000 iterations
- `pipeline_machine_long_message_8k`: 24004 ns/op over 2000 iterations
- `pipeline_text_fail_0s`: 2049 ns/op over 20000 iterations
- `pipeline_text_ok`: 2118 ns/op over 20000 iterations

Findings filed (one bounded issue each, `status:needs-review`):

- #84 `test:` local sink doubles in `console_streams` vs the shared
  `ScriptedWriter` standard — type:task, medium/low
- #85 `improvement:` active machine mode makes `Console` reads noninteractive
  (06.15 remaining cell) — type:improvement, medium/medium
- #86 `chore:` accept ADR-28 for the machine error document — type:task,
  low/medium
- #87 `test:` measure the full output pipeline in the performance baseline
  (bench header also names the wrong package) — type:task, medium/low
- #88 `spike:` record macOS manual evidence for the output-failure matrix (D41)
  — type:task, unknown/medium
- #89 `chore:` pass clippy with all features enabled — type:task, low/low

Sweep negatives (checked, no finding): 0 TODO/FIXME in `crates/`; old `console`
macro re-export (`lib.rs:59`) is the intentional SPEC-16 migration diagnostic;
`__internal` `invoke_native_*` re-exports are the generated-code seam.

Route note: single sequential audit unit on one tree; no Writer trigger reason
(no parallel units, no context backstop). One read-only explorer mapped the
substage evidence before tracking (see Log).

## Log

- L1 (2026-12-13): User: "Adelante" — answered "Auditoría aquí" to the scope
  question, selecting this worktree audit over the release/Kody continuation.
  Issue #30 (`type:task`, `status:ready`, `priority:high`) is the only open
  issue in the repository.
- L2 (2026-12-13): Explorer evidence handoff (read-only, tests not executed):
  GitHub #9,#10,#12–#20,#22–#28 all closed; no 06.01–06.18 parent blocks #30.
  Plan traceability stale at `plan/06-console-results-and-errors.md:289-290`
  (06.15/06.16 shown `- pending`; GitHub #25/#26 closed via PR47/PR53) —
  parent spot-checked lines 260-299, confirmed. Tentative dispositions:
  pass 06.01/03/04/05/06/07/08/09/10/14/16/18; partial 06.02 (public output
  interface), 06.11–06.13 (ADR-28 still Proposed), 06.15 (machine→noninteractive
  cell remaining in SPEC-16); deferred-evidence 06.17 (no manual macOS record
  in tree, D41 pending in ADR-32/SPEC-17). Compiled examples found:
  `getting_started.rs`, `complex_cli.rs`, plus doctests. Only Stage 06 bench:
  `machine_render.rs` (document build + `render_json`, not the full pipeline;
  header wrongly names `-p coconsole`). Sweep hints: 0 TODO/FIXME in `crates/`;
  local sinks in `console_streams.rs` duplicate shared `ScriptedWriter`;
  re-exports at `lib.rs:59,165-171` to review, not proven unused.
- L3 (2026-12-13): Audit executed inline (T1–T5). Quality matrix, slice gates,
  compiled examples, Windows-gnu check, and bench baseline recorded above
  under Audit results. Verified corrections to the explorer's tentative map:
  06.02 is pass, not partial — SPEC-17 states the slice "adds no public output
  interface" by design, so the plan row's `partial` is stale traceability, not
  a code gap (no issue filed). Findings filed as #84–#89, all
  `status:needs-review`. Plan traceability rows 06.02/06.15/06.16/06.19
  corrected in the same change. Stage 06 completion NOT claimed: #84–#89
  remain unresolved. Next step: maintainer triage of #84–#89, then PR for
  this audit branch (draft, per org conventions).
- L4 (2026-12-12): #87 implemented on branch
  `AiluraCheetah/test-measure-the-full-output-pipeline-in-the-per`:
  bench header corrected to `coconsole-testing` (the same wrong-package
  header in the other four benches fixed too; all five documented
  commands run verbatim), `pipeline_*` cases added to `machine_render`
  through the captured entry against in-memory sinks, and the
  `coconsole-testing` dev-dependency enables the facade `json` feature
  (dev-only) so machine cases price the real machine pipeline instead
  of the feature-disabled error document. Numbers recorded in the
  full-pipeline addendum above; no numeric limits introduced.
