# Stage 05 — Application Runtime & Lifecycle

Status: in progress; completion gate not met. No dates or deadlines.
Substage implementation evidence is tracked in [Traceability](#traceability).

## Objective

Complete the application execution and lifecycle model on top of the existing declarative command and DI foundations. Deliver separate synchronous and asynchronous execution paths, optional runtime integration, validated execution context, lifecycle hooks, cooperative cancellation, signal handling and graceful shutdown primitives.

This stage integrates capabilities; it does not replace approved architecture or turn Coconsole into a process supervisor.

## Dependencies and constraints

- Build on the accepted contracts in Stage 02, the generated command and parser surfaces in Stage 03, and the DI contracts and implementation in Stage 04.
- Coordinate asynchronous command execution with async DI. Sync handlers must reject async dependencies transitively; no hidden `block_on`.
- A synchronous application must remain usable without Tokio. Async support is optional; Tokio `current_thread` is the default async runtime and multithread execution is an explicit declarative opt-in.
- Preserve the declarative-only public API: annotated functions and generated descriptors, explicit composition at the application root, no handwritten parallel component API or manual factories.
- Cancellation is cooperative; RAII governs resource release. Panics retain normal Rust behavior and are not converted into ordinary command errors.
- Hooks are annotated functions with generated adapters. Before hooks run in registration order; after/finally run in reverse. Preserve the primary result/error and report secondary finalization failures.
- Consumers own worker/daemon loops. Coconsole supplies lifecycle, signal and cancellation primitives only; no supervisor, scheduler, queue engine or workflow engine.
- Coordinate final output/finalization semantics with Stage 06, especially 06.18. Do not promise successful output before the agreed finalization boundary.
- The existing source files listed below are part of the scope even though some were created before Stage 05 was first specified. Their presence is not evidence that the corresponding Stage 05 behavior is complete.

See [approved decisions](../references/decisions.md), [runtime specification](../docs/specifications/runtime-and-io.md), [crate boundaries](../docs/architecture/crate-boundaries.md), [master plan](README.md), and [dependency strategy](dependencies.md).

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 05.01 | Application composition | Compose a validated application from generated command, service and lifecycle declarations at one root |
| 05.02 | Synchronous executor | Complete the runtime-free synchronous execution path |
| 05.03 | Asynchronous executor | Execute generated async handlers and async service dependencies without blocking adapters |
| 05.04 | Tokio integration | Optional Tokio integration with `current_thread` as the default async mode |
| 05.05 | Multithread runtime | Declarative opt-in to Tokio multithread execution |
| 05.06 | Execution validation | Validate execution mode and reject transitive async dependencies from sync handlers before construction |
| 05.07 | Execution context | Carry per-invocation state and validated execution capabilities without introducing a public service-locator API |
| 05.08 | Hook descriptors | Define generated, typed hook descriptors and their registration metadata |
| 05.09 | Hook macros | Generate adapters for annotated before, after and finally functions |
| 05.10 | Before hooks | Run before hooks in registration order; a failure prevents handler invocation |
| 05.11 | After hooks | Observe the handler outcome in reverse registration order without replacing or mutating it |
| 05.12 | Finally hooks | Finalize initiated lifecycle work in reverse order, including the defined before-failure path |
| 05.13 | Failure propagation | Preserve primary command failures and report secondary after/finalization failures |
| 05.14 | Fast execution paths | Handle help, version and supported introspection without business initialization or unnecessary runtime startup |
| 05.15 | Cancellation primitives | Provide cooperative cancellation and safe lifecycle/resource handoff |
| 05.16 | Signal handling | Provide portable signal-to-cancellation integration behind an optional capability |
| 05.17 | Graceful shutdown | Define shutdown signaling and orderly completion without promising interruption of blocking work |
| 05.18 | Persistent applications | Support consumer-owned worker/daemon loops through primitives; do not implement a supervisor |
| 05.19 | Lifecycle integration | Integrate execution, DI, hooks, cancellation, output/finalization and process status |
| 05.20 | Stage consolidation and architectural audit | Audit the integrated stage, verify all preceding issues and create separate remediation issues for every actionable finding ([#195](https://github.com/ailuracollective/coconsole/issues/195)) |
| 05.21 | Planned execution | Planned-command contract: prepare an immutable plan, authorize under runtime-owned dry-run/confirmation/force policy, then apply or simulate with the same serializable outcome and no side effects ([#224](https://github.com/ailuracollective/coconsole/issues/224)) |

## Traceability

States reflect merged implementation evidence linked from this repository.
A substage marked implemented has its implementation merged; completing
the stage still requires the 05.20 consolidation/audit gate.

| Substage | Issue | State | Evidence |
| --- | --- | --- | --- |
| 05.01 | [#198](https://github.com/ailuracollective/coconsole/issues/198) | implemented | Root composition validation merged in [#217](https://github.com/ailuracollective/coconsole/pull/217) |
| 05.02 | [#111](https://github.com/ailuracollective/coconsole/issues/111) | implemented (audit: pass) | Closed COMPLETED; synchronous executor predates Stage 05 tracking (scope defined in #197) — verified by the 05.20 audit against `sync_execution` and the minimal-feature test run |
| 05.03 | #199 | implemented | Caller-polled async executor; [odd task](../odd/tasks/async-execution.md) |
| 05.04 | #200 | implemented | [#249](https://github.com/ailuracollective/coconsole/pull/249); [odd task](../odd/tasks/tokio-runtime-integration.md) |
| 05.05 | #201 | implemented | [#255](https://github.com/ailuracollective/coconsole/pull/255); [odd task](../odd/tasks/tokio-multithread-optin.md) |
| 05.06 | #202 | implemented | [#250](https://github.com/ailuracollective/coconsole/pull/250); [odd task](../odd/tasks/execution-mode-graph-validation.md) |
| 05.07 | #203 | implemented | [#256](https://github.com/ailuracollective/coconsole/pull/256); [odd task](../odd/tasks/invocation-execution-context.md) |
| 05.08 | #204 | implemented | [#260](https://github.com/ailuracollective/coconsole/pull/260); [odd task](../odd/tasks/generated-lifecycle-hook-descriptors.md) |
| 05.09 | #205 | implemented | [#263](https://github.com/ailuracollective/coconsole/pull/263); [odd task](../odd/tasks/generated-lifecycle-hook-adapters.md) |
| 05.10 | #206 | implemented | [#264](https://github.com/ailuracollective/coconsole/pull/264); [odd task](../odd/tasks/before-hook-dispatch.md) |
| 05.11 | #207 | implemented | [#265](https://github.com/ailuracollective/coconsole/pull/265); [odd task](../odd/tasks/after-hook-dispatch.md) |
| 05.12 | #208 | implemented | [#266](https://github.com/ailuracollective/coconsole/pull/266); [odd task](../odd/tasks/finally-hook-dispatch.md) |
| 05.13 | #209 | implemented | [#268](https://github.com/ailuracollective/coconsole/pull/268); [odd task](../odd/tasks/preserve-primary-failures.md) |
| 05.14 | [#210](https://github.com/ailuracollective/coconsole/issues/210) | implemented (audit: pass) | Closed COMPLETED; `fast_paths` suite plus the 05.19 help/version pins (row was stale `pending` until the 05.20 audit) |
| 05.15 | [#211](https://github.com/ailuracollective/coconsole/issues/211) | implemented | [odd task](../odd/tasks/cooperative-cancellation-primitives.md) |
| 05.16 | [#212](https://github.com/ailuracollective/coconsole/issues/212) | implemented | [odd task](../odd/tasks/signal-cancellation-bridge.md) |
| 05.17 | [#213](https://github.com/ailuracollective/coconsole/issues/213) | implemented | [odd task](../odd/tasks/graceful-application-shutdown.md) |
| 05.18 | [#214](https://github.com/ailuracollective/coconsole/issues/214) | implemented (audit: pass; merged in #313) | Reusable borrowed `try_run_with_args` on both composed types + signal bridging in-process; consumer-loop suite and live-signal pin — [odd task](../odd/tasks/consumer-owned-persistent-applications.md) |
| 05.19 | [#215](https://github.com/ailuracollective/coconsole/issues/215) | implemented (audit: pass; merged in #314) | Integrated lifecycle suite over composed applications (public captured paths + caller-polled async), sync bind-before-mode-check unification, SPEC-15 boundary paragraph; output commit-order remains POC-04/06.18 — [odd task](../odd/tasks/lifecycle-integration.md) |
| 05.20 | [#195](https://github.com/ailuracollective/coconsole/issues/195) | in progress (audit executed; stage not consolidated) | Evidence-based audit with per-substage dispositions and filed follow-ups #305–#312 plus reopened #224 — [odd task](../odd/tasks/stage-05-audit.md) |
| 05.21 | [#224](https://github.com/ailuracollective/coconsole/issues/224) | implemented | Core gate (`Authorization`/`Plan`/`PlannedOutcome`/`planned_decision`) + facade `run_planned` pipeline, SPEC-15 paragraph, `planned_execution` suite — [odd task](../odd/tasks/planned-execution.md); reopened by the 05.20 audit after closure without implementation (plan pinning only, #229) |

### Audit outcome (05.20, #195)

The consolidation audit ran against the integrated stack head (implementation substages verified individually in the table above; full evidence, quality matrix with exact commands/results, and unavailable coverage in the [audit logbook](../odd/tasks/stage-05-audit.md)). Verdicts: 05.01–05.19 pass (05.18 merged in #313; 05.19 merged in #314); 05.07 advisories from the #203 review converted to follow-ups; 05.21 fails as recorded-complete without implementation and is deferred via reopened #224. Actionable findings, each its own bounded issue in `status:needs-review`: [#305](https://github.com/ailuracollective/coconsole/issues/305) (dispatch phase asserts), [#306](https://github.com/ailuracollective/coconsole/issues/306) (dispatch input split), [#307](https://github.com/ailuracollective/coconsole/issues/307) (shared test helpers), [#308](https://github.com/ailuracollective/coconsole/issues/308) (`tokio_multithread` setter vs SPEC-13), [#309](https://github.com/ailuracollective/coconsole/issues/309) (unused public `LifecycleOutcome`), [#310](https://github.com/ailuracollective/coconsole/issues/310) (all-features clippy), [#311](https://github.com/ailuracollective/coconsole/issues/311) (stale SPEC-13/SPEC-15 sentences), [#312](https://github.com/ailuracollective/coconsole/issues/312) (async binding-failure coverage). The stage is **not consolidated**: #195 stays open until the remediation issues above (and reopened #224) are resolved and the stack PRs land, per the completion gate below.


## Existing implementation files in scope

The following repository files already exist and MUST be inspected as part of the corresponding work. Extend or refactor them only where the substage requires it; do not duplicate their responsibilities in parallel modules merely to make the plan fit the current layout.

| Substage | Existing files that form part of the work |
| --- | --- |
| 05.01 | `crates/coconsole/src/application.rs`; `crates/coconsole/src/commands.rs`; `crates/coconsole/src/lib.rs`; `crates/coconsole-core/src/lib.rs` |
| 05.02 | `crates/coconsole/src/execution.rs`; `crates/coconsole/src/parser.rs`; `crates/coconsole/src/application.rs`; `crates/coconsole/src/text_output.rs`; `crates/coconsole-core/src/command.rs` |
| 05.03–05.06 | `crates/coconsole-core/src/command.rs`; `crates/coconsole/src/execution.rs`; `crates/coconsole-container/src/graph.rs`; `crates/coconsole-macros/src/descriptor.rs`; `experiments/01-07-execution-models/README.md`; `experiments/01-07-execution-models/src/lib.rs`; `experiments/01-15-platform-features/README.md`; `experiments/01-15-platform-features/Cargo.toml` |
| 05.07 | `crates/coconsole-core/src/lifecycle.rs`; `crates/coconsole/src/execution.rs`; `crates/coconsole/src/application.rs` |
| 05.08–05.09 | `crates/coconsole-core/src/lifecycle.rs`; `crates/coconsole-macros/src/lib.rs`; `crates/coconsole-macros/src/descriptor.rs`; `crates/coconsole-macros/src/support.rs` |
| 05.10–05.13 | `crates/coconsole-core/src/lifecycle.rs`; `crates/coconsole/src/execution.rs`; `crates/coconsole/src/application.rs`; `crates/coconsole/src/text_output.rs`; `crates/coconsole-macros/src/lib.rs`; `experiments/01-08-hooks/README.md` |
| 05.14 | `crates/coconsole/src/application.rs`; `crates/coconsole/src/execution.rs`; `crates/coconsole/src/parser.rs`; `crates/coconsole/src/text_output.rs` |
| 05.15 | `crates/coconsole-core/src/lifecycle.rs`; `crates/coconsole-container/src/registry.rs`; `crates/coconsole-container/src/singleton_slot.rs`; `experiments/01-07-execution-models/README.md`; `experiments/01-07-execution-models/src/lib.rs` |
| 05.16–05.18 | `crates/coconsole-core/src/lifecycle.rs`; `crates/coconsole/src/application.rs`; `crates/coconsole/tests/graceful_shutdown.rs`; `crates/coconsole/tests/signal_cancellation.rs`; `crates/coconsole/tests/fixtures/signal-probe/src/main.rs`; `experiments/01-15-platform-features/README.md`; `experiments/01-15-platform-features/src/main.rs`; `experiments/01-15-platform-features/run-matrix.py`; `references/api-examples.md` |
| 05.19 | All source files listed above, plus `crates/coconsole-core/src/outcome.rs`, `docs/specifications/runtime-and-io.md`, and the Stage 06 output/finalization files identified by 06.18 |
| 05.20 | All Stage 05 source, test, fixture, manifest, documentation and experiment files; `Cargo.toml`; `scripts/check_architecture.py`; `docs/quality.md`; `plan/work-management.md` |
| 05.21 | `crates/coconsole-core/src/lifecycle.rs`; `crates/coconsole/src/execution.rs`; `crates/coconsole/src/application.rs`; `docs/specifications/runtime-and-io.md` |

These are existing files to inspect, not a mandate to preserve every current implementation detail. If work moves or consolidates a responsibility, update this table and retain traceability to the replacement. Files not yet present must be identified as new deliverables in their implementation issue rather than presented as existing references.

## Normative references

- [ADR-13 — Separate sync and async execution](../docs/decisions/ADR-13.md) and [SPEC-13](../docs/specifications/runtime-and-io.md#spec-13).
- [ADR-14 — Cooperative cancellation and Rust panic behavior](../docs/decisions/ADR-14.md) and [SPEC-14](../docs/specifications/runtime-and-io.md#spec-14).
- [ADR-15 — Annotated lifecycle hooks](../docs/decisions/ADR-15.md) and [SPEC-15](../docs/specifications/runtime-and-io.md#spec-15).
- [ADR-23 — Persistent application boundary](../docs/decisions/ADR-23.md) and [SPEC-23](../docs/specifications/runtime-and-io.md#spec-23).
- [SPEC-16/17 — Stream roles, results and status](../docs/specifications/runtime-and-io.md#spec-16).
- [Stage 04 — Dependency Injection](04-dependency-injection.md), especially async DI, cancellation and handler injection.
- [Stage 06 — Console, Results & Errors](06-console-results-and-errors.md), especially output/finalization integration.

## Required issue references

Implementation issues must link to the relevant substage, source files, ADR/SPEC and concrete blockers. Keep each issue independently actionable and bounded. Do not create implementation issues from this plan until its prerequisites and exact ownership are checked against the current repository. Record actual issue IDs and blocker relations here when issues are created; do not invent placeholder issue numbers.

The final consolidation issue is mandatory:

- [#195 — Stage 05 consolidation and architectural audit (05.20)](https://github.com/ailuracollective/coconsole/issues/195).
- It MUST run after the Stage 05 implementation issues reach their intended disposition.
- It MUST verify the actual code and evidence against every preceding Stage 05 issue; a merged PR or closed issue alone is not proof of compliance.
- It MUST inspect dead/unused code, unreachable or redundant paths, duplication/repetition, unnecessary abstractions and layers, incomplete or partially implemented behavior, incorrect behavior, error propagation, lifecycle ordering, over-engineering, tests, documentation, feature boundaries and architectural compliance.
- It MUST run existing quality checks and relevant test/feature/platform matrices, recording exact commands, results and unavailable coverage. Do not add arbitrary thresholds or new analysis tools without evidence.
- Every independently actionable finding MUST become its own specific GitHub issue with evidence, bounded scope, acceptance criteria, priority, type/complexity labels and links to the affected Stage 05 issue(s). Findings MUST NOT remain only as prose in the audit.
- Update this plan with pass/partial/fail/deferred dispositions and links to every remediation issue. Keep #195 open until this is complete.

## Completion gate

Stage 05 implementation is complete only when all implementation substages have verified acceptance evidence, sync-only applications remain runtime-free, async behavior and runtime selection are explicit, hook ordering and failure precedence are covered, cancellation/signal/shutdown behavior is bounded and portable, and lifecycle/output finalization is integrated with Stage 06.

Stage 05 MUST NOT be declared complete until the mandatory 05.20 audit (#195) has verified all prior issue outcomes and every actionable defect or quality gap has been recorded in its own remediation issue. Stage 05 MUST NOT be declared consolidated until those remediation issues are resolved and their fixes are verified.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. Use the existing [quality policy](../docs/quality.md) and [work management](work-management.md).


### Stage 05 implementation issue index

The implementation work is tracked by these issues. 05.02 predates this planning update and is reused rather than duplicated. Every issue is associated with the Stage 05 milestone except where noted; verify issue state and dependencies before starting work.

- [05.01 — #198](https://github.com/ailuracollective/coconsole/issues/198)
- [05.02 — #111](https://github.com/ailuracollective/coconsole/issues/111)
- [05.03 — #199](https://github.com/ailuracollective/coconsole/issues/199)
- [05.04 — #200](https://github.com/ailuracollective/coconsole/issues/200)
- [05.05 — #201](https://github.com/ailuracollective/coconsole/issues/201)
- [05.06 — #202](https://github.com/ailuracollective/coconsole/issues/202)
- [05.07 — #203](https://github.com/ailuracollective/coconsole/issues/203)
- [05.08 — #204](https://github.com/ailuracollective/coconsole/issues/204)
- [05.09 — #205](https://github.com/ailuracollective/coconsole/issues/205)
- [05.10 — #206](https://github.com/ailuracollective/coconsole/issues/206)
- [05.11 — #207](https://github.com/ailuracollective/coconsole/issues/207)
- [05.12 — #208](https://github.com/ailuracollective/coconsole/issues/208)
- [05.13 — #209](https://github.com/ailuracollective/coconsole/issues/209)
- [05.14 — #210](https://github.com/ailuracollective/coconsole/issues/210)
- [05.15 — #211](https://github.com/ailuracollective/coconsole/issues/211)
- [05.16 — #212](https://github.com/ailuracollective/coconsole/issues/212)
- [05.17 — #213](https://github.com/ailuracollective/coconsole/issues/213)
- [05.18 — #214](https://github.com/ailuracollective/coconsole/issues/214)
- [05.19 — #215](https://github.com/ailuracollective/coconsole/issues/215)
- [05.20 — #195](https://github.com/ailuracollective/coconsole/issues/195)
