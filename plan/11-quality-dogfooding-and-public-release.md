# Stage 11 — Quality, Dogfooding & Public Release

Status: planned. No dates or deadlines.

## Objective

Validate actual use, performance, packaging and distribution.

## Dependencies and constraints

All MVP gates for final release; individual audits, benchmarks and dogfooding
start earlier. Licensing and packaging must be complete.

See [approved decisions](../references/decisions.md) and
[master plan](README.md). Dependency notes are planning guidance, not existing
GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 11.01 | Feature matrix | Supported Cargo feature combinations, including which subsystems (container, hooks, Tokio) are opt-in features so minimal consumers compile and link only what they use |
| 11.02 | Dependency audit | Find unnecessary dependencies, including duplicated stacks (own parser alongside `clap_builder`; `toml_edit` in proc-macros) |
| 11.03 | Architecture audit | Responsibilities and coupling |
| 11.04 | Security audit | Secrets, permissions, resources |
| 11.05 | Binary size benchmarks | Executable size |
| 11.06 | Startup benchmarks | Startup latency |
| 11.07 | Memory benchmarks | RAM and allocations |
| 11.08 | Execution benchmarks | Runtime performance |
| 11.09 | Compilation benchmarks | Build time and disk usage, including incremental rebuild after a one-file change and macro-generated code size per command |
| 11.10 | Scalability benchmarks | Command/service count growth |
| 11.11 | Performance budgets | Measured absolute and relative limits |
| 11.12 | Regression prevention | CI performance thresholds |
| 11.13 | Platform compatibility | Linux, Windows, macOS |
| 11.14 | MSRV validation | Determine minimum Rust version |
| 11.15 | Real-world dogfooding | Build real applications |
| 11.16 | Public API review | Ergonomics and consistency, including generated companion paths (`module::handler::COMMAND`) consumers must name |
| 11.17 | Documentation validation | Verify examples and guides |
| 11.18 | Release automation | Versioning and publication |
| 11.19 | Crate packaging | Publishable packages and dependencies |
| 11.20 | Alpha release | Initial crates.io publication |

## Traceability

Release-stage substages are gating substages; every substage is pending
except 11.14 (MSRV 1.91 declared and CI-verified, issue #66).
Baseline measurements tracked under POC-10/POC-11 do not by themselves implement
any substage below.

| Substage | Issue | State | Evidence |
| --- | --- | --- | --- |
| 11.01 | — | pending | POC-11 matrix evidence; catalog undecided (ADR-26); dogfooding measurements show unused subsystems are compiled and linked into minimal binaries |
| 11.02 | — | pending | Dogfooding evidence: consumer trees carry both clap and framework crates, plus a `toml_edit` stack in proc-macros that measured consumers do not exercise |
| 11.03 | — | pending | — |
| 11.04 | — | pending | — |
| 11.05 | — | pending | POC-10 baselines only |
| 11.06 | — | pending | POC-10 baselines only |
| 11.07 | — | pending | POC-10 baselines only |
| 11.08 | — | pending | POC-10 baselines only |
| 11.09 | — | pending | POC-13 macro-cost evidence only; dogfooding incremental measurements show the LTO relink dominates single-file rebuilds in both framework and clap builds |
| 11.10 | — | pending | POC-10 baselines only |
| 11.11 | — | pending | Budgets undecided (ADR-25) |
| 11.12 | — | pending | — |
| 11.13 | — | pending | POC-11 matrix evidence |
| 11.14 | #66 | done | MSRV 1.91 measured (1.90 fails on `const TypeId::of`), declared in manifests, proven by the MSRV CI job (ADR-26) |
| 11.15 | — | pending | — |
| 11.16 | — | pending | — |
| 11.17 | — | pending | — |
| 11.18 | — | pending | — |
| 11.19 | — | pending | — |
| 11.20 | — | pending | — |

## Completion gate

Documented, reproducible public alpha validated in real applications.

All relevant tests, documentation, dependency checks, portability and
performance evidence must accompany the work. See
[work management](work-management.md).
