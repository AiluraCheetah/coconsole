# Work management and quality gates

## GitHub structure

- Milestone: one stage, e.g. Stage 04: Dependency Injection. No due date.
- Parent issue: one substage, e.g. 04.07 Singleton Resolution.
- Subissues: concrete implementation tasks when the parent is too large, e.g. storage contract, lazy initialization, shared ownership, concurrent resolution, retry tests, guarantee documentation.
- Record explicit blocked-by links once actual issues are created.

Milestones and stages 00–01 are fully refined before implementation issues are opened. Later work is refined as evidence becomes available. This file does not create any GitHub milestones or issues.

## Required issue specification

Purpose; scope and non-goals; architecture and source references; dependencies; exact expected behavior; illustrative APIs; edge cases and failures; tests; measurable acceptance criteria; documentation; relevant feature/platform checks. Use English. Agents must not invent out-of-scope behavior or change approved contracts without evidence.

## Cross-cutting definition of done

| Area | Requirement |
| --- | --- |
| Testing | Every new behavior is covered; macro positive/negative tests where relevant; tests use the per-crate support module — no new lock, counter, or build/reset helper is redeclared in a test file (enforced by `scripts/check_test_organization.py`) |
| Documentation | Public contracts documented; examples compiled |
| Architecture | Crate boundaries and declarative-only component API respected |
| Performance | Measure cost of abstractions and regressions against comparable baselines |
| Security | Review secrets, permissions, resource handling and dependency risks |
| Portability | Linux, Windows and macOS behavior considered and tested as relevant |
| Features | Check affected combinations, including minimal builds |
| Ergonomics | Consistent conventions for humans and agents |
| Rust idioms | Ownership, RAII, errors and traits; no unnecessary hidden clones or runtimes |
| AI-friendly | Predictable diagnostics, canonical metadata and structured results |

## Performance evidence

Baselines: Rust std; direct Clap; Clap with manual DI; Clap + Serde + TOML; Clap + Tokio. Measure equivalent workloads and build profiles: binary size, latency, peak RAM/allocations, execution, build time/disk, dependencies and scaling (1/10/100/500 commands). Establish numeric limits only after results. CI tolerances must be measured, not arbitrary.

## Dogfooding candidates

| Application | Validation |
| --- | --- |
| Ailura CLI | Commands, configuration and generation |
| AI Factory | Async, persistent processes, signals and cancellation |
| Idenumbra CLI | Validation and structured results |
| Nombres con Alma CLI | Data processing and external services |
| Coconsole CLI | General ergonomics and scaffolding |

Not all migrations are necessary for alpha. Pick representative real applications and record findings.
