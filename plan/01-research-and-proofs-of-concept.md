# Stage 01 — Research & Proofs of Concept

Status: complete. No dates or deadlines. Substage evidence is tracked in
[Traceability](#traceability); unresolved decision residuals live in the
[open-evidence register](../docs/specifications/open-evidence.md), not in
this stage's completion state.

## Objective

Validate approved behavior before committing to production implementations.

## Dependencies and constraints

00.02, 00.04, 00.05, 00.07; POCs run independently. Keep prototypes isolated; do not automatically promote experimental code to production.

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 01.01 | Procedural macros | Code generation, hygiene and diagnostics |
| 01.02 | Command descriptors | Preserve functions and generate registrable descriptors |
| 01.03 | Heterogeneous signatures | Arguments, flags and injected dependencies |
| 01.04 | Clap integration | Parsing, groups and global flags |
| 01.05 | Dependency ownership | T, Arc<T>, Arc<dyn Trait> |
| 01.06 | Container concurrency | Cycles, cancellation, concurrent initialization and retry |
| 01.07 | Execution models | Separate sync and async |
| 01.08 | Lifecycle hooks | Ordering, failure and interruption |
| 01.09 | Output normalization | Trait coherence and heterogeneous returns |
| 01.10 | Canonical metadata | Parser, help and introspection parity |
| 01.11 | Configuration engine | Figment versus own loader |
| 01.12 | TOML persistence | Atomic writes, locking, document preservation |
| 01.13 | Testing isolation | Overrides and isolated resources |
| 01.14 | Performance baselines | Reproducible equivalent baselines |
| 01.15 | Cross-platform feasibility | Linux, Windows, macOS |
| 01.16 | Research consolidation | Record findings and resulting decisions |

## Traceability

Every substage below ran as an isolated experiment under
[`experiments/`](../experiments/README.md) and was consolidated in
[01.16](../experiments/01-16-evidence-index/README.md) (#45). Decision
residuals named there are tracked per POC in the
[open-evidence register](../docs/specifications/open-evidence.md).

| Substage | Issue | State | Evidence |
| --- | --- | --- | --- |
| 01.01 | #23 | implemented | [Experiment 01-01](../experiments/01-01-macro-hygiene/README.md); [#39](https://github.com/ailuracollective/coconsole/pull/39) |
| 01.02 | #24 | implemented | [Experiment 01-02](../experiments/01-02-command-descriptors/README.md); [#40](https://github.com/ailuracollective/coconsole/pull/40) |
| 01.03 | #25 | implemented | [Experiment 01-03](../experiments/01-03-heterogeneous-parameters/README.md); [#40](https://github.com/ailuracollective/coconsole/pull/40) |
| 01.04 | #26 | implemented | [Experiment 01-04](../experiments/01-04-clap-hierarchy/README.md); [#40](https://github.com/ailuracollective/coconsole/pull/40) |
| 01.05 | #27 | implemented | [Experiment 01-05](../experiments/01-05-di-ownership/README.md); [#41](https://github.com/ailuracollective/coconsole/pull/41) |
| 01.06 | #28 | implemented | [Experiment 01-06](../experiments/01-06-di-recovery/README.md); [#41](https://github.com/ailuracollective/coconsole/pull/41) |
| 01.07 | #29 | implemented | [Experiment 01-07](../experiments/01-07-execution-models/README.md); [#41](https://github.com/ailuracollective/coconsole/pull/41) |
| 01.08 | #30 | implemented | [Experiment 01-08](../experiments/01-08-hooks/README.md); [#42](https://github.com/ailuracollective/coconsole/pull/42) |
| 01.09 | #31 | implemented | [Experiment 01-09](../experiments/01-09-output/README.md); [#42](https://github.com/ailuracollective/coconsole/pull/42) |
| 01.10 | #32 | implemented | [Experiment 01-10](../experiments/01-10-metadata/README.md); [#42](https://github.com/ailuracollective/coconsole/pull/42) |
| 01.11 | #33 | implemented | [Experiment 01-11](../experiments/01-11-config-engine/README.md); [#43](https://github.com/ailuracollective/coconsole/pull/43) |
| 01.12 | #34 | implemented | [Experiment 01-12](../experiments/01-12-toml-persistence/README.md); [#43](https://github.com/ailuracollective/coconsole/pull/43) |
| 01.13 | #35 | implemented | [Experiment 01-13](../experiments/01-13-test-isolation/README.md); [#44](https://github.com/ailuracollective/coconsole/pull/44) |
| 01.14 | #36 | implemented | [Experiment 01-14](../experiments/01-14-performance-baselines/README.md); [#44](https://github.com/ailuracollective/coconsole/pull/44) |
| 01.15 | #37 | implemented | [Experiment 01-15](../experiments/01-15-platform-features/README.md); [#44](https://github.com/ailuracollective/coconsole/pull/44) |
| 01.16 | #38 | implemented | [Consolidation index](../experiments/01-16-evidence-index/README.md); [#45](https://github.com/ailuracollective/coconsole/pull/45) |

## Completion gate

Evidence for fundamental contracts and justified technology choices; unresolved risks explicitly recorded.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
