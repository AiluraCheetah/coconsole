# Stage 04 — Dependency Injection

Status: complete. No dates or deadlines.

## Objective

Implement lazy DI with explicit ownership and declarative constructors.

## Dependencies and constraints

01.05–01.07; relevant 02 contracts and 03 adapters. Async portions coordinate with 05.03–05.05, 05.15; no dependency of container on commands. Crates: coconsole-container, coconsole-macros.

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links; Stage 04 issue traceability is recorded under [Traceability](#traceability).

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 04.01 | Service descriptors | Service representation |
| 04.02 | Service attribute | #[service] |
| 04.03 | Singleton attribute | #[singleton] |
| 04.04 | Service registration | Declarative service composition |
| 04.05 | Registry freezing | Freeze before execution |
| 04.06 | Transient resolution | Resolve owned T |
| 04.07 | Singleton resolution | Resolve shared Arc<T> |
| 04.08 | Trait bindings | Arc<dyn Trait> resolution |
| 04.09 | Optional dependencies | Optional resolution semantics |
| 04.10 | Dependency graph | Graph representation |
| 04.11 | Graph validation | Missing and incompatible dependencies |
| 04.12 | Circular dependency detection | Direct, transitive and concurrent cycles |
| 04.13 | Lazy initialization | Construct only requested dependencies |
| 04.14 | Concurrent initialization | Coordinate singleton construction |
| 04.15 | Failure and retry | Recover from failed constructors |
| 04.16 | Cancellation recovery | Reset cancelled initializations |
| 04.17 | Service overrides | Explicit replacement before freeze |
| 04.18 | Handler injection | Integrate commands and container |
| 04.19 | Container diagnostics | Resolution diagnostics |
| 04.20 | Atomic singleton cancellation handoff | Atomic handoff of a cancelled singleton initialization (#181) |
| 04.21 | Typed dependency error propagation | Typed service dependency resolution errors reach callers (#182) |
| 04.22 | Constructor error source preservation | Constructor error sources preserved through erased resolution (#183) |
| 04.23 | Service replacement consolidation | Consolidated replacement entry points and invariants (#184) |
| 04.24 | Shared macro syntax utilities | Shared conditional attribute parsing in macros (#185) |
| 04.25 | Stage 04 plan reconciliation | Plan, status and issue traceability reconciled with repository state (#186) |
| 04.26 | Bounded transient reentrancy | Reentrant transient resolution fails as a cycle instead of overflowing the stack (#233) |

## Traceability

States reflect the linked issues' current disposition. Completed substages above are not reclassified; only follow-up and outstanding work is tracked here.

| Issue | Substage | State | Evidence |
| --- | --- | --- | --- |
| [#143](https://github.com/ailuracollective/coconsole/issues/143) | 04.14 | implemented | Concurrent initialization with cross-task wait-edge cycle detection landed in [#188](https://github.com/ailuracollective/coconsole/pull/188) |
| [#145](https://github.com/ailuracollective/coconsole/issues/145) | 04.16 | implemented | Cancellation recovery landed in [#180](https://github.com/ailuracollective/coconsole/pull/180); the residual handoff race is isolated as 04.20 |
| [#146](https://github.com/ailuracollective/coconsole/issues/146) | 04.19 | implemented | Diagnostics contract pinned in [#196](https://github.com/ailuracollective/coconsole/pull/196); evidence in [04-19 review](../docs/reviews/04-19-container-diagnostics.md) |
| [#181](https://github.com/ailuracollective/coconsole/issues/181) | 04.20 | implemented | Atomic cancellation handoff landed in [#187](https://github.com/ailuracollective/coconsole/pull/187) |
| [#182](https://github.com/ailuracollective/coconsole/issues/182) | 04.21 | implemented | Typed error propagation landed in [#189](https://github.com/ailuracollective/coconsole/pull/189) |
| [#183](https://github.com/ailuracollective/coconsole/issues/183) | 04.22 | implemented | Constructor error source preservation landed in [#190](https://github.com/ailuracollective/coconsole/pull/190) |
| [#184](https://github.com/ailuracollective/coconsole/issues/184) | 04.23 | implemented | Replacement entry-point consolidation landed in [#192](https://github.com/ailuracollective/coconsole/pull/192) |
| [#185](https://github.com/ailuracollective/coconsole/issues/185) | 04.24 | implemented | Shared macro attribute parsing landed in [#193](https://github.com/ailuracollective/coconsole/pull/193) |
| [#186](https://github.com/ailuracollective/coconsole/issues/186) | 04.25 | implemented | This plan reconciliation |
| [#233](https://github.com/ailuracollective/coconsole/issues/233) | 04.26 | implemented | Transient resolution-depth bound landed in [#234](https://github.com/ailuracollective/coconsole/pull/234) (issue closed on merge); ADR-12/SPEC-12 already required runtime cycle detection, but 04.12/04.14/POC-02 never named transient reentrancy |

## Completion gate

Safe heterogeneous resolution without implicit clones, known deadlocks or duplicate successful singletons.

The gate also requires evidence for concurrent cross-slot cycle handling ([#143](https://github.com/ailuracollective/coconsole/issues/143)), cancellation races ([#181](https://github.com/ailuracollective/coconsole/issues/181)), error propagation with preserved sources ([#182](https://github.com/ailuracollective/coconsole/issues/182), [#183](https://github.com/ailuracollective/coconsole/issues/183)) and diagnostics ([#146](https://github.com/ailuracollective/coconsole/issues/146)).

Evaluation (2026-12-10): all four gate evidences exist — cross-slot cycles #188, cancellation handoff #187, error propagation with sources #189/#190, diagnostics #196 — and 04.26's disposition is implemented (#233 closed on #234 merge; `transient_reentrancy` test passes). The container suite passes in full (114 tests, 0 failed). The mandatory consolidation audit (`plan/README.md:35`) was executed in the same change set and recorded in [04-consolidation-audit.md](../docs/reviews/04-consolidation-audit.md) (findings F1–F3, none blocking; attested by the maintainer via PR review/merge). Gate met: this stage reads `complete`.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
