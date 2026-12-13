# Open decisions and required evidence

This is an evidence register, not a list of accepted API choices or completed
prototypes.
[Stage 01](../../plan/01-research-and-proofs-of-concept.md#substages) defines
the experiments; this register records their source (consolidated here after the
validation reference was retired). Test approved constraints without choosing an
API by inference. Capture commands, feature combinations, platform/toolchain,
observations and failures; 01.16 consolidates findings and any resulting
decision. A candidate becomes normative only after approval, not because it
appears in a test scaffold.

Status vocabulary, applied per entry below:

- **Evidence collected:** the linked experiment ran and its results are
  consolidated — for Stage 01 in the
  [01.16 evidence index](../../experiments/01-16-evidence-index/README.md),
  for later experiments in their own README. Residual unverified cases stay
  named in the entry's status line; "collected" never means "all cases
  passed".
- **Decision recorded:** an ADR or a normative specification now owns the
  choice, linked from the status line. An approved plan section may
  reference such a decision but never originates one; an experiment's own
  conclusion never qualifies.
- **Decision pending:** no approved choice is recorded yet. The entry stays
  in this register until its decision status points at the owning
  ADR/specification; evidence alone does not close an entry. Each clause
  carries a plain trigger line naming its future owner (ADR, SPEC, or
  stage substage).

## POC-01

**Descriptors, syntax and parser edge cases.**

**Status:** evidence collected (experiments 01-01–01-04, consolidated in 01.16).

- core representation — recorded (SPEC-02–07; Stage 02/03 implementation)
- layout/allocation/collision strategy — pending; trigger: ADR-02
- mixed root/subcommand policy — pending; trigger: ADR-07

[Plan 01.01–01.04](../../plan/01-research-and-proofs-of-concept.md#substages).
Compile positive and negative cases demonstrating preserved callable functions,
generated descriptors, explicit composition, grouped and heterogeneous inputs,
and diagnostics for unsupported signatures and collisions. Compare static and
dynamic descriptor representations, namespace/hygiene, cfg, visibility,
re-exports and renamed dependencies. Test root-only, grouped and nested commands
with global options on either side. Show how root/subcommand coexistence,
aliases, short/long collisions, reserved names, defaults, repeatability,
negation, counting and requires/conflicts behave in Clap before documenting
their exact grammar.

### POC-02

**DI storage, trait bindings and concurrent initialization.**

**Status:** evidence collected (experiments 01-05–01-06, consolidated in 01.16;
prototype bounds must not be generalized).

- core DI contracts — recorded (SPEC-09–12; Stage 04 implementation)
- async cancellation after task drop / wait-graph cleanup / bounded fairness —
  pending; trigger: ADR-12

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

**Status:** evidence collected (experiment 01-07, consolidated in 01.16).

- execution modes (opt-in Tokio, current-thread default, explicit multithread,
  sync rejects transitive async) — recorded (SPEC-13/14; implemented
  05.04–05.06)
- blocking-work preemption — recorded limitation (SPEC-13/14 cooperative
  cancellation; aborting running blocking work did not preempt it)

[Plan 01.07 and 01.15](../../plan/01-research-and-proofs-of-concept.md#substages).
Build a sync-only app and verify its dependency tree has no Tokio. Test direct
and transitive async rejection, async current-thread and opt-in multithread
execution, help/version/introspection fast paths and cooperative cancellation.
Exercise signals, exit statuses and platform behavior on Linux, Windows and
macOS. Host-runtime embedding stays deferred.

### POC-04

**Hook adapters, cleanup and output ordering.**

**Status:** evidence collected (experiments 01-08–01-09, consolidated in 01.16);
the output-commit/finalization boundary is decided in #28 (SPEC-15 P4);
real writer failures / streaming output modes remain pending (ADR-15).

- hook ordering and failure propagation — recorded (SPEC-15; implemented
  05.08–05.13)
- output-commit/finalization boundary — decided (#28, Stage 06 sole
  owner): deferred render-after-finalization retained with zero delta
  from #215, recorded normatively in the SPEC-15 P4 paragraph in
  [runtime-and-io.md](runtime-and-io.md#spec-15). Evidence: #29
  merged-stream traces over the implemented order (candidate orders
  evaluated analytically in the P4 table/replay), extended in #28 with
  merged-stream machine-cell traces; commit-time output-failure
  classes are pinned by 06.17 (#56)
- real writer failures / streaming output modes — pending; trigger: ADR-15

[Plan 01.08–01.09](../../plan/01-research-and-proofs-of-concept.md#substages);
[implementation 05.19](../../plan/05-application-runtime-and-lifecycle.md#substages)
and [06.18](../../plan/06-console-results-and-errors.md#substages). Collect
execution traces for successful and failing before, handler, after and finally
actions, interruption, and failure during output. Determine hook pairing, lazy
dependencies, and whether/how the failing before hook is eligible for cleanup.
Preserve the observed handler result for after hooks and the primary error when
one exists. Secondary-error reporting and exit-status precedence were decided
in #209 (SPEC-15): secondaries are retained in deterministic execution order and
reported on stderr after the primary outcome; with no primary failure the first
secondary fixes the exit status.

**Resolved conflict (decision recorded in #28):** early success output
can be irrevocable if cleanup subsequently fails; output deferred until
finalization may affect explicit output and streaming. The #29 spike
captured both streams and the exit code for handler success/failure ×
finally-failure, finally-failure with no primary error, after-hook
interplay, and explicit handler output, under the current code;
candidate orders were evaluated by replaying the precedence/render
rules over those traces (SPEC-15 P4 table). Completed triples are
identical across orders; the discriminating observable is commit
position (bytes exposed before the finally verdict exists, and
irrevocable in every order for explicit consumer writes). SPEC-15 P4
decides: retain render-after-finalization — framework output commits
only after finalization completes, in text and machine renderings
alike; no early commit is introduced without reopening P4 under its
ADR-15 revisit trigger.

### POC-05

**Result normalization and stderr framing.**

**Status:** evidence collected (experiment 01-09, consolidated in 01.16;
framing decided under ADR-28, Accepted #86).

- stderr framing (strict machine mode vs framed diagnostics protocol) —
  decision recorded: ADR-28 (Accepted, #86; maintainer decision via
  coordinator 2026-12-11) chooses one versioned JSON document as the whole
  stderr payload; the ADR-28 acceptance trigger is met

[Plan 01.09 and 01.15](../../plan/01-research-and-proofs-of-concept.md#substages);
[implementation 06.12–06.17](../../plan/06-console-results-and-errors.md#substages).
Compile native and custom returns with JSON off/on, without overlapping blanket
implementations or mandatory serialization for text-only output. Measure actual
stdout, stderr and exit status for unit/ExitCode results, parse and handler
failures, auxiliary warnings/progress, partial writes, noninteractive input and
broken pipes. Verify a consumer can distinguish diagnostics from structured
errors without assuming an unapproved field or delimiter.

**Open conflict:** stderr is both the diagnostics channel and the
structured-error channel. Plain diagnostics plus JSON can make whole-stream
parsing ambiguous. Strict framing, diagnostic suppression and any permitted
interleaving had to be decided from the captured cases. ADR-28
(Accepted, #86) approves the single versioned stderr document and
rejects newline-delimited JSON records (see Alternatives in
ADR-28).

### POC-06

**Metadata representation and parity.**

**Status:** evidence collected (experiment 01-10, consolidated in 01.16).

- metadata representation (tested) — recorded (SPEC-21)
- nested metadata parity — pending; trigger: SPEC-21 amendment
- reserved names — pending; trigger: SPEC-21 amendment (only after collision
  tests)

[Plan 01.10](../../plan/01-research-and-proofs-of-concept.md#substages).
Compare consumed parser input, help, completion and introspection for groups,
effective names, aliases, defaults, cardinality and conflicts. Test independent
schema versioning, arbitrary validator disclosure, and exclusion of injected
inputs and secrets. Run with JSON absent, basic JSON and optional JSON Schema.
Demonstrate discovery without service or runtime startup and propose exact
reserved names only after collision tests.

### POC-07

**Configuration engine and dotenv precedence.**

**Status:** evidence collected (experiment 01-11, consolidated in 01.16; a
timeboxed `config`-rs provenance spike for 07.01 phase 1 and a SPEC-19
fixture + real-file benchmark verification for phase 2 are recorded in
[07-01](../../experiments/07-01-config-provenance-spike/README.md); the
engine selection is recorded in ADR-33 and dotenv precedence remains
unselected).

- configuration engine selection — selected in
  [ADR-33](../../docs/decisions/ADR-33.md) (Accepted; maintainer
  approval in review on 2026-12-13; evidence: experiment 07-01,
  issue #97, PR #98)
- dotenv precedence — pending; trigger: ADR-18

[Plan 01.11](../../plan/01-research-and-proofs-of-concept.md#substages).
Compare Figment and a lightweight loader on identical typed merge inputs and
validation/provenance requirements. Capture override precedence, recursion,
array replacement and isolated environment/dotenv results. Compare size, start
time, memory and maintenance burden; do not select an engine or dotenv
precedence solely from ergonomics.

### POC-08

**Platform persistence.**

**Status:** evidence collected on Linux (experiments 01-12 and 01-15,
consolidated in 01.16).

- persistence semantics on Linux (locking, fault handling, document
  preservation) — recorded (SPEC-20)
- physical durability / unsupported filesystems / non-Linux persistence —
  pending; trigger: ADR-20

[Plan 01.12 and 01.15](../../plan/01-research-and-proofs-of-concept.md#substages).
Exercise concurrent writers and injected failures, verifying locking over the
entire read-modify-write operation, replacement behavior, invalid-file
preservation, comments/unknown fields and redaction. Test permissions, symlink
behavior and durability across target platforms. Record unsupported cases and
prove either safe replacement or observable failure without data loss; don't
assume atomic rename is portable in all situations.

### POC-09

**Test harness isolation.**

**Status:** evidence collected (experiment 01-13, consolidated in 01.16; no
exported fixture API is selected).

- test isolation behavior (concurrent instances, no cross-test leakage) —
  evidence collected
- exported fixture API + checker implementation — pending; trigger: stage:08
  (normative SPEC/ADR to be created in Stage 08; the
  [test standardization design](../../docs/designs/standardizing-tests-and-stage-08-testing-tools.md),
  approved with #267, is non-normative input specifying the shared test layout
  and checker)

[Plan 01.13](../../plan/01-research-and-proofs-of-concept.md#substages).
Run separate application instances concurrently with different singleton
values, inputs, environment, streams and temporary paths. Verify no cross-test
leakage, declared test-only substitutions, real handler invocation, and
independent sync and async paths.

### POC-10

**Benchmarks and budgets.**

**Status:** evidence collected (experiment 01-14, consolidated in 01.16).

- reproducible local baselines — recorded (SPEC-25)
- numeric budgets / portable speed claims / generated-size projections —
  pending; trigger: ADR-25 (requires repeated benchmark/toolchain runs first)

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
including the hosted eight-configuration portability matrix; the matrix settles
none of the clauses below).

- exact MSRV — recorded (ADR-26): 1.91, declared in the manifests and
  proven by the MSRV CI job (issue #66); production feature catalog —
  pending; trigger: ADR-26 (Stage 11 substages 11.01–11.03 and 11.13 own
  the remaining evidence)
- Windows console interrupt delivery + network filesystems — pending; trigger:
  ADR-22

[Plan 01.15–01.16](../../plan/01-research-and-proofs-of-concept.md#substages)
and
[11.01–11.03, 11.13](../../plan/11-quality-dogfooding-and-public-release.md#substages).
Show dependency and compile results for minimal sync, default JSON, JSON
disabled, optional async/current-thread and multithread, config, and full
feature sets, including feature unification. Check signals, paths, locks,
Unicode and non-UTF-8 inputs where supported, pipes and exit codes on Linux,
Windows and macOS. The lowest verified stable Rust version has been
reported and declared as the exact MSRV (1.91, issue #66); the production
feature catalog remains pending.

### POC-12

**Cross-crate composition and grafting.**

**Status:** evidence collected
([experiment 01-17](../../experiments/01-17-cross-crate-coco-composition/README.md),
issue #170).

- cross-crate composition/grafting observed (base exports compose downstream and
  in a host, collisions rejected, standalone root reuse works) — experiment
  conclusion only (non-normative; no ADR/SPEC originates a decision)
- DI shared-service diamond, hooks, configuration, packaging metrics —
  unevidenced (out of slice; related Stage 05.01 root composition #217 does not
  cover the diamond case); trigger: not yet scoped (no substage owns them yet)

### POC-13

**Macro compilation cost at scale.**

**Status:** evidence collected
([experiment 03-18](../../experiments/03-18-macro-build-cost/README.md), raw
results in `evidence-linux.json`, Rust 1.100.1 on Linux x86_64).

- quote-without-reparse candidate — experiment conclusion (non-normative): do
  not land from this run; no ADR/SPEC originates a decision and no production
  change is proposed
- wall-clock CI budget — experiment conclusion (non-normative): do not add from
  a single shared runner; compile times, runtime, and byte counts stay evidence
  for repeatable paired comparisons, and a future paired study owns any
  reduction decision

### POC-14

**Full-application dogfooding.**

**Status:** evidence collected ([experiment
11-15](../../experiments/11-15-full-console-app/README.md): a complete
multi-command app — tree, DI, hooks, sync and async leaves,
persistence, help/version, `--json` — built and run against the public
facade on Linux).

- full-app composition observed — experiment conclusion only
  (non-normative; no ADR/SPEC originates a decision)
- `--json` envelope for serializable returns, storage semantics,
  non-Linux platforms, live signals — unevidenced in this spike;
  trigger: stage:11.15 (with 11.16 public API review)
- pure-Clap recreation ([experiment
  11-15-clap](../../experiments/11-15-clap-tasklane/README.md)) passes
  the identical smoke suite, reads the same TSV file, and differs only
  in clap-native help cosmetics; clippy clean where the coconsole
  version warns `type_complexity` on handler signatures

## Audit risks (retired validation reference)

Scope creep; ownership and DI deadlocks; procedural macro complexity; hidden
runtimes; lazy initialization not equivalent to small binaries; feature
unification; config read/write conflation; metadata/parser divergence; Clap
constraints; public API maintenance; portability. Other blind spots: shell
completions, non-UTF8 paths, broken pipes, secrets in shell history,
permissions, cancellation, localization, scaffold overwrite safety,
child-process signal/exit propagation, dependency security, distribution and
update policy. Prioritize real use cases over speculative abstractions.

## Prompt provider evidence (post-MVP)

Validate root-only registration, duplicate rejection, immutable provider
identity, standalone root composition, custom provider without Inquire, no Clap
dependency in the provider contract, cancellation, terminal restoration, secret
handling, noninteractive and JSON stream safety. Use a test provider and shared
conformance tests. Advanced prompt implementation remains deferred.
