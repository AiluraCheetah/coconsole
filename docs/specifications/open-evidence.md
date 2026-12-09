# Open decisions and required evidence

This is an evidence register, not a list of accepted API choices or completed
prototypes. [Stage 01](../../plan/01-research-and-proofs-of-concept.md#substages)
defines the experiments; [the validation reference](../../references/validation.md#required-pocs)
records their source. Test approved constraints without choosing an API by
inference. Capture commands, feature combinations, platform/toolchain,
observations and failures; 01.16 consolidates findings and any resulting
decision. A candidate becomes normative only after approval, not because
it appears in a test scaffold.

Status vocabulary, applied per entry below:

- **Evidence collected:** the linked experiment ran and its results are
  consolidated — for Stage 01 in the
  [01.16 evidence index](../../experiments/01-16-evidence-index/README.md),
  for later experiments in their own README. Residual unverified cases stay
  named in the entry's status line; "collected" never means "all cases
  passed".
- **Decision recorded:** an ADR, normative specification, or approved plan
  section now owns the choice, linked from the status line.
- **Decision pending:** no approved choice is recorded yet. The entry stays
  in this register until its decision status points at the owning
  ADR/specification/plan section; evidence alone does not close an entry.

### POC-01

**Descriptors, syntax and parser edge cases.**

**Status:** evidence collected (experiments 01-01–01-04, consolidated in
01.16); decision recorded for the core representation in SPEC-02–07 and the
Stage 02/03 implementation. Decision pending (ADR-02/ADR-07 follow-ups):
descriptor layout, allocation and collision strategy remain proposals, and
the explicit mixed root/subcommand policy is still unapproved.

[Plan 01.01–01.04](../../plan/01-research-and-proofs-of-concept.md#substages).
Compile positive and negative cases demonstrating preserved callable functions,
generated descriptors, explicit composition, grouped and heterogeneous inputs,
and diagnostics for unsupported signatures and collisions. Compare static and
dynamic descriptor representations, namespace/hygiene, cfg, visibility,
re-exports and renamed dependencies. Test root-only, grouped and nested
commands with global options on either side. Show how root/subcommand coexistence,
aliases, short/long collisions, reserved names, defaults, repeatability, negation,
counting and requires/conflicts behave in Clap before documenting their exact
grammar.

### POC-02

**DI storage, trait bindings and concurrent initialization.**

**Status:** evidence collected (experiments 01-05–01-06, consolidated in
01.16); decision recorded for the core contracts in SPEC-09–12 and the
Stage 04 implementation — prototype bounds must not be generalized.
Decision pending (ADR-12 follow-up): async cancellation after task drop,
wait-graph cleanup and bounded fairness under realistic contention.

[Plan 01.05–01.06](../../plan/01-research-and-proofs-of-concept.md#substages).
Demonstrate `T`, `Arc<T>` and `Arc<dyn Trait>` ownership without cloning service
values; measure the bounds needed by each path, including `Send`, `Sync` and
`'static`. Show declarative trait binding, duplicates, replacements, freeze,
and optional missing vs. registered-failing resolution. Use bounded,
deterministically coordinated tests for direct, transitive and cross-task
cycles, contention, constructor failure/cancellation, waiter outcomes and later
retry. Assert shared identity after success, one successful publication and no
deadlock; don't choose a cell or graph algorithm without evidence.

### POC-03

**Sync/async integration and portability.**

**Status:** evidence collected (experiment 01-07, consolidated in 01.16);
decision recorded in SPEC-13/14 and the Stage 05 constraints, implemented
in 05.04–05.06 (opt-in Tokio, current-thread by default, explicit
multithread, sync handlers reject transitive async dependencies). Aborting
running blocking work did not preempt it; cancellation stays cooperative.

[Plan 01.07 and 01.15](../../plan/01-research-and-proofs-of-concept.md#substages).
Build a sync-only app and verify its dependency tree has no Tokio. Test direct
and transitive async rejection, async current-thread and opt-in multithread
execution, help/version/introspection fast paths and cooperative cancellation.
Exercise signals, exit statuses and platform behavior on Linux, Windows and
macOS. Host-runtime embedding stays deferred.

### POC-04

**Hook adapters, cleanup and output ordering.**

**Status:** evidence collected (experiments 01-08–01-09, consolidated in
01.16; full ordering remained open there). Decision recorded in part:
Stage 05 hook order and failure propagation are implemented (05.08–05.13).
Decision pending: the output-commit/finalization boundary with Stage 06
(05.19, 06.18) and the ADR-15/ADR-17 follow-ups on real writer failures.

[Plan 01.08–01.09](../../plan/01-research-and-proofs-of-concept.md#substages);
[implementation 05.19](../../plan/05-application-runtime-and-lifecycle.md#substages)
and [06.18](../../plan/06-console-results-and-errors.md#substages).
Collect execution traces for successful and failing before, handler, after and
finally actions, interruption, and failure during output. Determine hook
pairing, lazy dependencies, and whether/how the failing before hook is eligible for
cleanup. Preserve the observed handler
result for after hooks and the primary error when one exists.
Secondary-error reporting and exit-status precedence were decided in #209
(SPEC-15): secondaries are retained in deterministic execution order and
reported on stderr after the primary outcome; with no primary failure the
first secondary fixes the exit status.

**Open conflict:** early success output can be irrevocable if cleanup subsequently
fails; output deferred until finalization may affect explicit output and streaming.
No approved order remains between committing stdout and running finally.
Capture both streams and the exit code for these cases before choosing a policy.

### POC-05

**Result normalization and stderr framing.**

**Status:** evidence collected (experiment 01-09, consolidated in 01.16);
no framing or new error fields are approved. Decision pending in
Stage 06 (06.12–06.17) and the ADR-15/ADR-17 follow-ups: strict machine
stderr mode versus framed diagnostics protocol, decided from captured
real writer/streaming cases.

[Plan 01.09 and 01.15](../../plan/01-research-and-proofs-of-concept.md#substages);
[implementation 06.12–06.17](../../plan/06-console-results-and-errors.md#substages).
Compile native and custom returns with JSON off/on, without overlapping blanket
implementations or mandatory serialization for text-only output. Measure actual
stdout, stderr and exit status for unit/ExitCode results, parse and handler
failures, auxiliary warnings/progress, partial writes, noninteractive input and
broken pipes. Verify a consumer can distinguish diagnostics from structured errors
without assuming an unapproved field or delimiter.

**Open conflict:** stderr is both the diagnostics channel and the structured-error
channel. Plain diagnostics plus JSON can make whole-stream parsing ambiguous.
Strict framing, diagnostic suppression and any permitted interleaving must be
decided from the captured cases. Neither newline-delimited JSON nor a single
stderr document is approved.

### POC-06

**Metadata representation and parity.**

**Status:** evidence collected (experiment 01-10, consolidated in 01.16);
decision recorded for the tested representation in SPEC-21. Decision
pending: nested metadata parity needs further evidence, and exact
reserved names are proposed only after collision tests.

[Plan 01.10](../../plan/01-research-and-proofs-of-concept.md#substages).
Compare consumed parser input, help, completion and introspection for groups,
effective names, aliases, defaults, cardinality and conflicts. Test independent
schema versioning, arbitrary validator disclosure, and exclusion of injected
inputs and secrets. Run with JSON absent, basic JSON and optional JSON Schema.
Demonstrate discovery without service or runtime startup and propose exact
reserved names only after collision tests.

### POC-07

**Configuration engine and dotenv precedence.**

**Status:** evidence collected (experiment 01-11, consolidated in 01.16);
neither engine nor dotenv precedence is selected. Decision pending in
Stage 07 with the ADR-18/ADR-20 follow-up evidence (larger comparable
inputs, dotenv precedence, maintenance burden).

[Plan 01.11](../../plan/01-research-and-proofs-of-concept.md#substages).
Compare Figment and a lightweight loader on identical typed merge inputs and
validation/provenance requirements. Capture override precedence, recursion,
array replacement and isolated environment/dotenv results. Compare size, start
time, memory and maintenance burden; do not select an engine or dotenv
precedence solely from ergonomics.

### POC-08

**Platform persistence.**

**Status:** evidence collected on Linux (experiments 01-12 and 01-15,
consolidated in 01.16). Decision pending: physical durability,
unsupported filesystems and non-Linux persistence remain unverified;
Stage 07 owns the choice with ADR-18/ADR-20 follow-up evidence.

[Plan 01.12 and 01.15](../../plan/01-research-and-proofs-of-concept.md#substages).
Exercise concurrent writers and injected failures, verifying locking over the
entire read-modify-write operation, replacement behavior, invalid-file
preservation, comments/unknown fields and redaction. Test permissions, symlink
behavior and durability across target platforms. Record unsupported cases and
prove either safe replacement or observable failure without data loss; don't
assume atomic rename is portable in all situations.

### POC-09

**Test harness isolation.**

**Status:** evidence collected (experiment 01-13, consolidated in 01.16);
no exported fixture API is selected. Decision recorded in part: the
[test standardization design](../../docs/designs/standardizing-tests-and-stage-08-testing-tools.md)
(approved with #267) specifies the shared test layout and checker;
implementing that checker and any fixture API remains Stage 08 work.

[Plan 01.13](../../plan/01-research-and-proofs-of-concept.md#substages).
Run separate application instances concurrently with different singleton
values, inputs, environment, streams and temporary paths. Verify no cross-test
leakage, declared test-only substitutions, real handler invocation, and
independent sync and async paths.

### POC-10

**Benchmarks and budgets.**

**Status:** evidence collected (experiment 01-14, consolidated in 01.16),
with reproducible local baselines under SPEC-25. Decision pending: no
numeric budgets, portable speed claims or static generated-size
projections are approved; ADR-22/ADR-25 require repeated
benchmark/toolchain runs first.

[Plan 01.14](../../plan/01-research-and-proofs-of-concept.md#substages).
Compare equivalent Rust std, Clap, Clap with manual DI, Clap with Serde/TOML
and Clap with Tokio applications without adding those baselines to the public
API. Record release settings, hardware, toolchain, repetitions and variability
for the measures in [SPEC-25](quality-and-packaging.md#spec-25), including
1/10/100/500 commands. Derive CI tolerances from measurements, not illustrative
numbers.

### POC-11

**Feature graph, MSRV and platform matrix.**

**Status:** evidence collected (experiment 01-15, consolidated in 01.16,
including the hosted eight-configuration portability matrix). Decision
pending: the matrix does not settle exact MSRV, Windows console
interrupt delivery, network filesystems or the production feature
catalog; Stage 11 (11.01–11.03, 11.13–11.14) owns the remaining evidence,
with ADR-22, ADR-25 and ADR-26 follow-ups recorded in 01.16.

[Plan 01.15–01.16](../../plan/01-research-and-proofs-of-concept.md#substages)
and [11.01–11.03, 11.13–11.14](../../plan/11-quality-dogfooding-and-public-release.md#substages).
Show dependency and compile results for minimal sync, default JSON, JSON
disabled, optional async/current-thread and multithread, config, and full feature
sets, including feature unification. Check signals, paths, locks, Unicode and
non-UTF-8 inputs where supported, pipes and exit codes on Linux, Windows and
macOS. Report the lowest verified stable Rust version for required dependencies
and features before declaring an exact MSRV.

### POC-12

**Cross-crate composition and grafting.**

**Status:** evidence collected ([experiment
01-17](../../experiments/01-17-cross-crate-coco-composition/README.md),
issue #170): a base crate's commands, group and service export and
compose in downstream crates and a host, collisions are rejected, and
standalone root reuse works. Decision pending for the areas that slice
left out of scope: DI shared-service diamond, hooks, configuration and
packaging metrics. The related Stage 05.01 root composition (#217) does
not cover the diamond case.

### POC-13

**Macro compilation cost at scale.**

**Status:** evidence collected ([experiment
03-18](../../experiments/03-18-macro-build-cost/README.md), raw results
in `evidence-linux.json`, Rust 1.100.1 on Linux x86_64); decision
recorded in the experiment: do not land the quote-without-reparse
candidate from that run, and do not add a wall-clock CI budget from a
single shared runner. Compile times, runtime and byte counts stay
evidence for repeatable paired comparisons, not portable thresholds;
a future paired study owns any reduction decision.
