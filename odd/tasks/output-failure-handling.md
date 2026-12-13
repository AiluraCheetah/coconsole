# Output failure handling per stream and platform — issue #27 (06.17)

Objective: implement the stream x failure-class matrix (D36/D37): stdout broken
pipe maps to 141, other framework write/flush failures map to failure (1), each
class gets a distinct diagnostic (text line; folded field in machine mode), and
a stderr failure is never retried — the primary status stands. Branch:
`AiluraCheetah/feat-output-failure-handling-per-stream-and-plat`. Delivery:
`ask-on-risk`; test runner: `cargo test --workspace --locked` (+ macro
fixtures).

## Specs

- S1: "stdout broken pipe maps to 141; other write/render failures map to
  failure (D36). Each failure class gets a distinct diagnostic where stderr
  accepts writes; if stderr itself fails, no retry happens and the primary
  status stands (D37)."
- S2: "Broken pipe, partial write, flush, and render failure handling per
  stream, including stderr-failure recursion (none)."
- S3: "Diagnostic classes for each failure kind (text line; folded field in
  machine mode with 06.13)."
- S4: "`output_failures` matrix per platform evidence source above." (CI on
  Linux/Windows, recorded manual evidence on macOS (D41).)
- S5: "Unrepresentable codes are construction failures (06.14), never conflated
  into this matrix."
- S6: "The stream x platform x failure-class matrix is implemented and proven,
  with output failures distinguishable from general command failures."

Design (from experiment 01-09 and the P5 deliverable): the single pipeline
rendering stage owns classification. Failure classes per stream: immediate
`BrokenPipe` write failure, partial write (some bytes accepted, then an error —
those bytes cannot be retracted), other write failure (including `WriteZero`),
and flush failure. Stdout: immediate broken pipe -> 141; flush broken pipe ->
141; partial and all other failures -> 1 (experiment 01-09 precedent). Stderr:
no diagnostic, no retry of any further write, primary status stands. Precedence:
a primary `CommandError` failure code stands over everything except that it
never reaches a stdout write; a stdout output failure supersedes
success/secondary status because the payload was not delivered; secondary
failures still report on stderr/document when stderr accepts writes. Machine
mode folds the output-failure diagnostic into the versioned document's
`diagnostics` (level `error`, same message text as the text line), with `error`
null when no primary `CommandError` exists. Framework pipeline writes flush
after writing (delivered-write semantics, as `Console` writes already do);
`Console` consumer writes keep propagating `io::Error` unchanged to the handler
(06.03 contract, pinned by `console_streams`) — the matrix classifies framework
writes only. `render_text` (`__internal`) drops its `io::Result` wrapper: output
failures are mapped to a status, not propagated. Route: inline (one cohesive
pipeline unit; no Writer trigger).

## Tasks

- T1 [S1–S4] RED: extend `crates/coconsole/tests/output_failures.rs` with
  failing-writer cases (stdout broken pipe/partial/write-zero/flush per class,
  stderr failure primary-stands + no-retry attempt counts) and machine-folding
  cases in `machine_rendering_tests.rs` (success and success+secondaries)
  (route: inline; status: done — RED observed as 12 compile errors against the
  old `io::Result<ExitCode>` signature)
- T2 [S1–S3,S6] Implement classification in
  `crates/coconsole/src/text_output.rs`: per-stream write/flush helpers
  returning classified failures, intended-status computation, text diagnostic +
  machine folded diagnostic paths, stderr no-retry; simplify process/captured
  boundaries; `render_text` returns `ExitCode` (route: inline; status: done)
- T3 [S2,S4] Update in-tree `render_text` callers and macro fixtures to the new
  signature; update the former
  `write_failures_are_not_silently_reported_as_success` case to the matrix
  expectation (route: inline; status: done)
- T4 [S4,S6] Docs: SPEC-17 output-failure paragraph with the matrix table, plan
  06.17 traceability row, rustdoc on the pipeline entry points (route: inline;
  status: done)
- T5 [S1–S6] Verification: focused `output_failures` + `machine_output` +
  `text_output` suites, full AGENTS.md quality gates, macro fixtures;
  independent verifier (Risk item 3) over the whole feature document (route:
  inline; status: done — verifier S1–S6 met on Linux, no blockers; Windows/macOS
  evidence remains CI/manual per D41)

## Log

- L1 (2026-12-11): "<https://github.com/ailuracollective/coconsole/issues/27>" —
  branch `AiluraCheetah/feat-output-failure-handling-per-stream-and-plat` at
  `34e8a0c` (#55). Issue #27 is OPEN, `status:needs-review`, complexity:high,
  priority:high; blockers discharged: P5 matrix decided (D36/D37 in
  `docs/designs/stage-06-console-results-and-errors.md`), 06.13 implemented
  (#23, PR #55), 06.14 implemented (#24, PR #54). Local implementation proceeds
  at the user's request on the dedicated branch (precedent #199/#13); the
  maintainer label flip to `status:ready` remains required before any PR can
  close it. Current behavior gaps verified in `text_output.rs`:
  `render_with_secondary_and_rendering` propagates write errors with `?`;
  `write_process_result_full_with_rendering` retries on the failed stderr lock
  (`writeln!`) and always returns `FAILURE` (1) — no 141, no per-stream classes,
  no flush classification, stderr retry violates D37.
- L2 (2026-12-11): Implemented inline (no Writer trigger: one cohesive pipeline
  unit; no parallel disjoint units). RED observed first (12 compile errors:
  tests expect the mapped `ExitCode`, baseline returned `io::Result`). GREEN:
  `OutputFailure` classification (stream x write/flush x accepted count) and
  `write_all_classified` in `text_output.rs`; every framework write flushes
  after writing; intended status computed before any write; stdout failures fix
  141/1 with a leading diagnostic (text line, or folded `error` diagnostic in
  the machine document with `error: null` when no primary exists); any stderr
  failure stops further writes with the decided status standing and no retry
  (the old boundary `writeln!` retry on the failed lock is gone); process
  boundary only binds locked streams, captured boundary returns the pipeline
  status directly. `render_text` (`__internal`) now returns `ExitCode`; in-tree
  tests and the `output-derive`/`command-output` macro fixtures updated; the
  former closed-slice case now pins failure (1), not success.
  `cargo test --workspace --locked` exit 0 after `cargo fmt --all`. Docs:
  SPEC-17 output-failure paragraph with the matrix table, plan 06.17 row
  implemented, rustdoc updated. Next: T5 full gates (clippy, fixtures,
  architecture, markdown lint) and independent verification (Risk item 3).
- L3 (2026-12-11): Independent verification (escalated item 3, baseline
  `34e8a0c`): S1–S6 MET on Linux, no blockers; S4 platform dimension unverified
  on this host (Windows CI / macOS manual evidence per D41 remain external).
  Verifier reproduced candidate and baseline suites in scratch copies (shared
  text/machine rows identical), probed interrupted retries, partial stderr
  writes, diagnostic-partial failure, mid-list secondary failure, ExplicitExit
  in machine mode, and a real closed OS pipe -> 141. Durable probes adopted:
  `output_failure_probes.rs` (12 scripted-sink unit tests) and
  `output_real_pipe.rs` (Unix real-pipe integration test); verifier scratch
  `/tmp/opencode/verify-5VXu3b` removed by parent. Final gates on the adopted
  tree: `cargo test --workspace --locked` exit 0 (lib 78 incl. probes), clippy
  `-D warnings`, fmt `--check`, `console_streams` 52, macro fixtures PASS,
  architecture check, python unittests, `make check-md`, `git diff --check`.
  Risk: item 3 (contracts others consume) — `__internal::render_text` drops
  `io::Result` (now returns the mapped `ExitCode`); all in-tree callers and
  fixtures updated. Next: commit the work unit on
  `AiluraCheetah/feat-output-failure-handling-per-stream-and-plat`; native
  review assess per RDD; push/PR only after the maintainer moves #27 to
  `status:ready`.
- L4 (2026-12-11): Work unit committed as `879ebbc`. Native RDD review over
  `34e8a0c..879ebbc` APPROVED (lineage `review-655c47b56d55e369`, 4 lenses:
  risk, resilience, readability, reliability; user granted candidate consent via
  the native envelope; reliability slot relaunched once after a transport
  binding refusal when STATUS reoffered it; acknowledgement burned,
  `authority: burned`). Advisories only, no correction opened: duplicated
  machine-document build/write block, bare 141 literal, convoluted
  `write_stderr_line`, three divergent failing-writer test doubles, unreachable
  `Failure` arm in `intended_status` (readability); plan evidence sentence
  overclaimed Windows real-pipe coverage, and flush `Interrupted` was terminal
  instead of retried (reliability). Follow-up commit closes the reliability pair
  (flush retry + two scripted probes; plan wording qualified: Windows real-pipe
  recorded unavailable, not claimed); readability suggestions stand as later
  work per the receipt. Reviewed boundary advances to `879ebbc`. Push/PR remain
  blocked on the maintainer `status:ready` flip for #27.
- L5 (2026-12-11): Follow-up committed as `0ea0be0` (flush `Interrupted` retry +
  two probes + plan evidence wording). Post-commit assess over
  `879ebbc..0ea0be0`: risk `medium`, `review_due: false` (`under_budget`) — no
  native review started; the slice stays pending the boundary until a high-risk
  commit or an explicit user request. Readability advisories from the approved
  review (machine-document block duplication, 141 literal, `write_stderr_line`
  shape, three failing-writer doubles, unreachable arm) stand as later work.
  Next: push/PR only after the maintainer moves #27 to `status:ready`.
- L6 (2026-12-12): PR #56 opened as draft at user request (head `5626fac`);
  review requested from @kodya via PR comment (fork lacks label/reviewer-request
  permission upstream). After `main` advanced with refactor #58 (`89aabf9`,
  workspace restructure), the branch was merged with `main` (#58) and conflicts
  resolved by porting, not by reverting either side: classification now lives in
  `src/output/render.rs` + `src/output/pipeline.rs` (`text_output.rs` deleted by
  the refactor; secondary lines keep the new streaming `write_secondary_failure`
  plus per-line classified flush); `machine_rendering_tests` cases and the new
  folding/no-retry tests live in `src/output/tests.rs`; scripted probes moved to
  `src/output/tests/probes.rs` (architecture-checker test exemption +
  support-home rules); the `output_failures` integration target was kept (gate
  commands in plan/SPEC still name it) but now imports through `tests/common`
  (TO-INT-01) and carries the Unix real-pipe case; the deleted `command-output`
  macro fixture stays deleted (its render call survives in `output-derive`).
  Gates on the merged tree: `cargo test --workspace --locked` exit 0, clippy
  `-D warnings`, fmt, `check_test_organization.py --current-substage 00.08` exit
  0, `check_architecture.py` exit 0, macro fixtures PASS, `make check-md`,
  `git diff --check`. Next: push the merge to the fork PR head and re-verify PR
  checks on the new SHA.
- L7 (2026-12-12): Infra-reuse pass at maintainer request. `OutputFailure` is
  now a `thiserror`-derived typed error in `output/render.rs` (the
  external-crate error pattern of coding-standard §5; `Display` is the class
  diagnostic, `#[source]` carries the `io::Error`), and the flush loop is shared
  via `flush_classified`. The three divergent failing-writer doubles (unit
  tests, scripted probes, `output_failures` integration) are replaced by one
  `ScriptedWriter` in the dev-only external leaf `coconsole-test-support`
  (ADR-22 sanctioned support home), used from all three sites; the readability
  advisory for writer duplication is closed by this. Gates: workspace tests exit
  0, clippy `-D warnings`, fmt, test-organization and architecture checks exit
  0, fixtures PASS.
- L8 (2026-12-12): Fixture/test-organization audit against the new testing
  guidelines (`docs/testing/README.md`, standardizing-tests design, checker
  rules). Macro fixtures comply (trybuild pass case `output-derive`; the deleted
  `command-output` fixture stays deleted; Python specials untouched) and
  downstream fixture packages comply (only the `ordering-probe` lockfile sync).
  One deviation corrected: the resurrected `tests/output_failures.rs`
  integration target contradicted the new catalog (main dissolved it; its 06.14
  rows live in `output` unit tests and `coconsole-core` units). Its
  integration-level rows (host-platform construction, per-class failing-sink
  matrix, Unix real pipe) moved into the existing capability file
  `tests/text_output.rs` (16 tests); rows already covered there or in units were
  not duplicated. Plan Slice D gate/enumeration/completion-gate references and
  SPEC-17 verify commands now name `text_output`; the testing catalog inventory
  count is updated. Gates: workspace tests, clippy, fmt, test-organization and
  architecture checks, macro fixtures, `make check-md` all pass on the merged
  tree.
- L9 (2026-12-12): Diff-size pass at maintainer request: dropped redundant tests
  with no unique function — five probes duplicating rows pinned in the `output`
  unit tests or integration (distinct-diagnostics meta-test,
  primary-failure-never-writes-stdout, flush-per-write counting, machine
  document flush failure, interrupted-flush-then-broken-pipe) and the
  integration write-zero row (already covered by the closed-slice case in the
  same file). `probes.rs` 419 -> 286 lines; lib tests 85 -> 80, `text_output` 16
  -> 15. Remaining probes keep unique edges only (interrupted retries, partial
  stderr writes, mid-list secondary failure, ExplicitExit in machine mode,
  supersession over a custom secondary code).
- L10 (2026-12-12): Review-response pass (CodeRabbit, Kody, Codecov). CR Minor:
  `Interrupted` retries in place on stdout only; on stderr it is a terminal
  failure keeping the decided status (write and flush loops), pinned by a new
  scripted probe — matches SPEC-17 as written. CR Major: the real-pipe test's
  English-substring assertion is Unix-only by gating the whole test
  `#[cfg(unix)]` (Windows real-pipe evidence remains recorded unavailable; `sh`
  spawn is Unix-only here). Kody: removed the stale "failure surfacing" SPEC
  sentence, documented the `Interrupted` rule in SPEC-17, and added ADR-32
  (Proposed) as the decision record for the 141/1 matrix and the `render_text`
  signature break, linked from SPEC-17 and indexed in
  `docs/decisions/README.md`. Codecov patch coverage (98.03%, 4 lines): the
  genuinely uncovered behavior was singular-byte diagnostic wording, the
  empty-primary-message blank line, the shared writer's default-kind message,
  and an unreachable match arm in `intended_status` (now `unreachable!` with the
  invariant stated); each is pinned by a behavior test asserting
  status/diagnostic/bytes, not by line execution alone.
