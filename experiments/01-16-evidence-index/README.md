# 01.16: Stage 01 evidence and implementation gates

[Issue #38](https://github.com/ailuracollective/coconsole/issues/38) ·
[Stage 01 plan](../../plan/01-research-and-proofs-of-concept.md#substages) ·
[Normative specification](../../docs/specifications/README.md) ·
[ADR review process](../../docs/decisions/change-process.md).

The prototypes below are evidence, not production code or a license to
change the specification. A failing control is intentional when documented
as such. An unverified case remains unverified even if the fixture or
repository workflow is green.

| Stage / issue | Experiment and normative scope | Observed evidence and implication |
| --- | --- | --- |
| 01.01 [#23](https://github.com/ailuracollective/coconsole/issues/23) | [Macro hygiene](../01-01-macro-hygiene/README.md), [SPEC-02/06](../../docs/specifications/commands.md) | Original calls, conditional declarations, visibility, re-exports and Cargo aliases worked in the tests. A hard-coded alias and nested `super::` signature are known negative controls. |
| 01.02 [#24](https://github.com/ailuracollective/coconsole/issues/24) | [Command descriptors](../01-02-command-descriptors/README.md), [SPEC-02/03/06](../../docs/specifications/commands.md) | Owned versus overlay metadata agrees on tested results; original-scope sibling adapter preserves the tested relative type path. Layout, allocation and collision strategy remain proposals. |
| 01.03 [#25](https://github.com/ailuracollective/coconsole/issues/25) | [Heterogeneous inputs](../01-03-heterogeneous-parameters/README.md), [SPEC-04/06](../../docs/specifications/commands.md) | Role-aware generated extraction agrees with a private reference control. Production input group derivation and result conversion were not tested. |
| 01.04 [#26](https://github.com/ailuracollective/coconsole/issues/26) | [Clap hierarchy](../01-04-clap-hierarchy/README.md), [SPEC-03/05/07](../../docs/specifications/commands.md) | Globals work across nested positions; preflight detects collisions before Clap's native debug panic. Explicit mixed root/subcommand policy is still unapproved. |
| 01.05 [#27](https://github.com/ailuracollective/coconsole/issues/27) | [DI ownership](../01-05-di-ownership/README.md), [SPEC-09–11](../../docs/specifications/dependency-injection.md) | Owned transient and shared trait/concrete bindings, optional errors and frozen replacement were exercised; do not generalize prototype bounds. |
| 01.06 [#28](https://github.com/ailuracollective/coconsole/issues/28) | [Concurrent recovery](../01-06-di-recovery/README.md), [SPEC-12](../../docs/specifications/dependency-injection.md#spec-12) | A wait graph and guarded initialization support cross-attempt cycle detection, contention and cooperative retry. Async future-drop and wake semantics are unverified. |
| 01.07 [#29](https://github.com/ailuracollective/coconsole/issues/29) | [Execution modes](../01-07-execution-models/README.md), [SPEC-13/14](../../docs/specifications/runtime-and-io.md) | A sync build has no Tokio; separate current-thread and explicit multithread runs work. Aborting running blocking work did not preempt it. |
| 01.08 [#30](https://github.com/ailuracollective/coconsole/issues/30) | [Hooks](../01-08-hooks/README.md), [SPEC-15](../../docs/specifications/runtime-and-io.md#spec-15) | Early commit leaves visible success when cleanup fails; delaying commit helps buffered output in the model, not all streaming cases. Full ordering remains open. |
| 01.09 [#31](https://github.com/ailuracollective/coconsole/issues/31) | [Output](../01-09-output/README.md), [SPEC-16/17](../../docs/specifications/runtime-and-io.md) | Subprocess tests compare strict and framed streams and show why mixed text/JSON is ambiguous; no framing or new error fields are approved. |
| 01.10 [#32](https://github.com/ailuracollective/coconsole/issues/32) | [Metadata](../01-10-metadata/README.md), [SPEC-21](../../docs/specifications/quality-and-packaging.md#spec-21) | Parser, help, actual completion, introspection and optional schema matched tested public inputs without starting services; nested parity needs further evidence. |
| 01.11 [#33](https://github.com/ailuracollective/coconsole/issues/33) | [Config engine](../01-11-config-engine/README.md), [SPEC-18/19](../../docs/specifications/configuration.md) | Both loaders satisfy the fixture. The lightweight variant was smaller and faster in the mini benchmark; neither engine nor dotenv precedence is selected. |
| 01.12 [#34](https://github.com/ailuracollective/coconsole/issues/34) | [TOML persistence](../01-12-toml-persistence/README.md), [SPEC-20](../../docs/specifications/configuration.md#spec-20) | Linux subprocess tests preserve documents under locking and injected faults. Physical durability, unsupported filesystems and non-Linux persistence remain unverified. |
| 01.13 [#35](https://github.com/ailuracollective/coconsole/issues/35) | [Test isolation](../01-13-test-isolation/README.md), [SPEC-24](../../docs/specifications/quality-and-packaging.md#spec-24) | Isolated concurrent apps preserve distinct services, environment, temp files and streams; shared controls expose interference. No exported fixture API is selected. |
| 01.14 [#36](https://github.com/ailuracollective/coconsole/issues/36) | [Benchmarks](../01-14-performance-baselines/README.md), [SPEC-25](../../docs/specifications/quality-and-packaging.md#spec-25) | Reproducible local CLI workload, five cumulative tiers and 200 raw samples. No numeric budgets, portable speed claims or static generated-size projections. |
| 01.15 [#37](https://github.com/ailuracollective/coconsole/issues/37) | [Platform and features](../01-15-platform-features/README.md), [SPEC-22/26](../../docs/specifications/quality-and-packaging.md) | Distinct feature combinations and localized platform probes are tested with separate evidence. The matrix does not settle exact MSRV, Windows console interrupt delivery, network filesystems or the production feature catalog. |

## Decision follow-ups

| Where to record a proposal, if needed | Evidence to collect before approval |
| --- | --- |
| [ADR-02](../../docs/decisions/ADR-02.md), [ADR-07](../../docs/decisions/ADR-07.md) | Descriptor layout and scope/visibility collision behavior across realistic declarations; root/subcommand coexistence and validated parser diagnostics. |
| [ADR-12](../../docs/decisions/ADR-12.md) | Async cancellation after task drop, wait-graph cleanup and bounded fairness under realistic contention. |
| [ADR-15](../../docs/decisions/ADR-15.md), [ADR-17](../../docs/decisions/ADR-17.md) | Real writer failures and explicit/streaming output, while comparing a strict machine stderr mode against a framed diagnostics protocol. |
| [ADR-18](../../docs/decisions/ADR-18.md), [ADR-20](../../docs/decisions/ADR-20.md) | Larger comparable configuration inputs, dotenv precedence, native replace/lock semantics, permissions and durability. |
| [ADR-22](../../docs/decisions/ADR-22.md), [ADR-25](../../docs/decisions/ADR-25.md), [ADR-26](../../docs/decisions/ADR-26.md) | Real generated commands, repeated benchmark/toolchain runs and the supported production feature/OS/MSRV matrix. |

## Next steps, not new decisions

- The evidence supports starting scoped core contracts in
  [Stage 02](../../plan/02-core-architecture.md#substages) under the existing
  ADRs: define the parser-neutral command, metadata, result and execution
  boundaries before committing a descriptor representation or exposing a
  generated-code surface.
- Keep behavior-level POC findings as contract tests when implementing the
  relevant slice: scoped collisions, separate sync/async paths, absence versus
  construction failure, retry after cancellation, and effective metadata parity.
- Before choosing changed or previously unspecified contracts, record evidence
  in a proposed ADR as needed: registration storage and collision policy,
  root coexistence, async initialization/recovery, output commit and stderr
  framing, configuration engine and dotenv precedence, native persistence, and
  a measured platform/budget/MSRV claim. No new ADR is accepted here.
- Keep prototype locks, dependencies, entry points and evidence under
  `experiments/`; do not copy them into the production workspace or infer
  cross-platform behavior of one spike from another spike's matrix.

## Verified integration evidence

- [Macros #39](https://github.com/ailuracollective/coconsole/pull/39),
  [descriptors and parser #40](https://github.com/ailuracollective/coconsole/pull/40),
  [DI and execution #41](https://github.com/ailuracollective/coconsole/pull/41),
  [hooks, output and metadata #42](https://github.com/ailuracollective/coconsole/pull/42),
  [configuration and persistence #43](https://github.com/ailuracollective/coconsole/pull/43),
  and [isolation, benchmarks and portability #44](https://github.com/ailuracollective/coconsole/pull/44)
  were integrated with Contribution policy and Rust CI passing. The root Rust CI does not
  execute each separate prototype; see the individual experiment evidence for their local runs.
- The standalone [hosted portability matrix](https://github.com/ailuracollective/coconsole/actions/runs/47629852147)
  actually exercised eight configurations on Linux, Windows and macOS. Each host recorded 46
  passing test invocations across feature selections (not 46 unique tests); all three jobs
  printed the observed dependency and test results. The
  [earlier macOS failure](https://github.com/ailuracollective/coconsole/actions/runs/47629499676)
  exposed EILSEQ on a non-UTF-8 filename. The corrected probe independently checks raw argv
  and the filesystem response: success must return the file contents; the specific
  macOS rejection must surface a path error, never silent success or data loss.
  Windows console delivery (as distinct from handler registration) remains unverified.
