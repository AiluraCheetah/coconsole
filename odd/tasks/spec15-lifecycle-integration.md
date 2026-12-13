# Issue #28 — SPEC-15 lifecycle integration (Stage 06.18)

Objective: land the SPEC-15 commit-order amendment as decided (deferred
retained, zero behavioral delta from #215) and extend commit-order evidence to
the machine, noninteractive, and output-failure modes that postdate the #29
spike. Branch: `SiddharthaGF/feat-lifecycle-integration-after-the-spec-15-or`.
Delivery: local work-unit commits on the feature branch; push/PR only on user
request. Test runner: `cargo test --workspace --locked` plus the AGENTS.md
quality set.

Design (user decision 2026-12-13, correct in #28 + extend evidence; #29 is NOT
reopened): PR #44 merged as "merge constitutes acceptance" of the P4 proposal,
but main never reconciled that state — SPEC-15 still reads proposal/pending,
POC-04 still reads decision-pending, plan/06 still lists POC-04 open and 06.18
pending without an issue. This slice records the acceptance normatively
(delta: none in timing, triples, or status precedence, now including the
machine document cell from #48 and the output-failure classes from #56),
extends ordering evidence with merged-stream machine traces (payload and the
single error document commit after finally hooks) and an integrated
noninteractive pin (classified read refusal as primary, finally failure as
secondary), and removes the orphaned candidate model-probe header whose probe
was deleted in the #58 test dedup (candidate orders are recorded analytically
in the SPEC-15 table over the captured current-order traces; no runnable
candidate-order claim remains). No production behavior change is planned; a
failing characterization pin is treated as a real coherence gap to fix, not
redefined away (precedent #215 A3).

## Specs

- S1: "hay que corregirla o extenderla" — la sub-issue #29 que quedó incompleta
  se corrige en #28 (estado normativo coherente) y se extiende su evidencia; no
  se reabre #29.
- S2: "Ordering traces (commit vs. diagnostics vs. finally vs. exit code) in
  `noninteractive`/`output_failures` per the amendment."
- S3: "Implemented 05.19 behaviors outside the stated delta are unchanged."
- S4: "Evidence captures per candidate order plus a recommendation recorded into
  the SPEC-15 amendment (P4), with sole ownership in Stage 06."
- S5: "Integration of results/output with lifecycle per the SPEC-15 amendment;
  no ordering decision restated here."
- S6: "`complexity:unknown` until 06.18a evidence lands; relabel then." —
  evidence has landed (#47/#48/#56 after the spike); relabel #28 when its size
  is known.
- Constraint: no production ordering change — the amendment records the
  implemented deferred order; output-failure and machine-folding cells are cited
  from their existing #48/#56 pins, not re-decided here.

Assumptions (marked): A1 — user-approved route (2026-12-13): correct + extend
inside #28, no reopened spike. A2 — candidate orders early/between remain
unimplemented; their per-order triples in the SPEC-15 table are an analytic
replay over captured current-order traces and the decided precedence rules, and
the text must say exactly that (the deleted model probe claimed more). A3 — a
failing new pin is a coherence gap to fix in production code, not an expectation
to edit away.

## Tasks

- T1 (S1, S4, S5): State correction — SPEC-15 P4 proposal → decided (deferred
  retained; delta none, including machine/output-failure cells), SPEC-16
  parenthetical, POC-04 status in open-evidence (boundary decided; real
  writer/streaming still pending ADR-15), plan/06 POC-04 + 06.18 rows, orphan
  model-probe header removal, testing README count. Route: inline. Status: done.
- T2 (S2): Machine merged traces — ordering-probe gains the `json` feature and
  machine modes (handler ok + finally fails; handler fails + finally fails)
  driven with `--json`; parent pins assert merged trace (payload/document after
  finally marker) and exit. Route: inline. Status: done (expected traces derived
  from SPEC-15/ADR-28 rules matched direct probe runs byte-for-byte, exits 7/1).
- T3 (S2): Noninteractive integrated pin — composed app, handler reads through
  an injected noninteractive `Console` (classified refusal as primary), finally
  hook fails (secondary); assert stdout/stderr/exit and hook order. Route:
  inline. Status: done (characterization held; no production change needed).
- T4 (S3, S6): Full quality suite, work-unit commits, #28 complexity relabel
  (`complexity:unknown` → sized), evidence recorded here. Route: inline. Status:
  done (this commit; test unit `df95c7b`; complexity relabeled to medium —
  evidence landed, no production change).

## Log

- L1: "Revisa también la sub isssue que quedó incompleta (confirmado), hay que
  corregirla o extenderla" — verified before acting: (1) status contradiction —
  PR #44 body states merge constitutes P4 acceptance, yet main reads "P4
  proposal — pending acceptance" (`docs/specifications/runtime-and-io.md`),
  POC-04 "decision pending maintainer acceptance"
  (`docs/specifications/open-evidence.md`), plan/06 POC-04 open and 06.18
  pending with issue `-`; (2) stale evidence — #44 merged 2026-12-11T15:42Z
  before #47 noninteractive, #48 machine document, and #56 output failures;
  `commit_ordering.rs` (9 tests green) had zero
  machine/noninteractive/output-failure traces and an orphaned model-probe
  header (probe deleted in #58 dedup).
- L2: User decision (2026-12-13): correct in #28 and extend evidence
  (Recommended) — accept P4 normatively with zero delta, clean SPEC/POC-04/plan
  state, add machine/noninteractive/output-failure ordering traces on this
  branch; do not reopen #29. Authorization to implement #28 established.
  Classification: large (cross-artifact normative correction + new process-level
  evidence + fixture feature change). Route: inline (one coherent behavior
  unit). Baseline commit: `f1f6339` (#56).
- L3: T1–T3 implemented and verified on the normalized tree:
  `cargo fmt --all -- --check`;
  `cargo clippy --workspace --all-targets --locked -- -D warnings` (exit 0);
  `cargo clippy -p coconsole --all-targets --features signals --locked -- -D warnings`
  (exit 0); `cargo check --workspace --locked`;
  `cargo check -p coconsole --no-default-features --locked`;
  `cargo test --workspace --locked` (exit 0, all suites ok incl.
  `commit_ordering` 12 passed); `--no-default-features --test commit_ordering`
  (12 passed); `--features json --test commit_ordering` (12 passed);
  `python3 -m unittest discover -s scripts -p "test_*.py"` (24 OK, 1 skipped);
  `python3 scripts/check_architecture.py` (passed);
  `python3 scripts/check_test_organization.py --current-substage 00.08` (exit
  0); `make check-md` (rumdl clean after reflow of the touched paragraphs);
  `git diff --check` clean. Characterization outcome: machine-cell merged traces
  and the noninteractive pin matched the SPEC-15 deferred expectation as-is — no
  production code change was needed, confirming the zero-delta claim of the
  amendment. Output-failure commit cells are cited in SPEC-15 from the existing
  06.17 pins (#56: text partial/immediate supersession probes and machine
  stdout-failure folding), which already pin the interplay at the pipeline
  stage; no duplicate pipeline cases were added.
- L4: Work-unit commits on
  `SiddharthaGF/feat-lifecycle-integration-after-the-spec-15-or`: `df95c7b`
  test(coconsole): extend commit-order traces to machine and noninteractive
  (#28); this docs commit (SPEC-15 P4 decided, POC-04 resolved, plan/06 06.18
  implemented, orphan header gone). #28 relabeled `complexity:unknown` →
  `complexity:medium` (S6: evidence landed; sized as a
  characterization-plus-docs slice with no production change). #29 stays closed
  and was not reopened (S1). Push/PR remain the user's decision; POC-04's
  remaining writer/streaming item stays pending under ADR-15, and 06.19
  consolidation stays pending. Risk: none — no production code changes; the
  normative text records the implemented deferred order and the new tests pin
  existing behavior in the machine/noninteractive cells.
