# Stage 11 — Quality, Dogfooding & Public Release

Status: planned. No dates or deadlines.

## Objective

Validate actual use, performance, packaging and distribution.

## Dependencies and constraints

All MVP gates for final release; individual audits, benchmarks and dogfooding start earlier. Licensing and packaging must be complete.

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 11.01 | Feature matrix | Supported Cargo feature combinations |
| 11.02 | Dependency audit | Find unnecessary dependencies |
| 11.03 | Architecture audit | Responsibilities and coupling |
| 11.04 | Security audit | Secrets, permissions, resources |
| 11.05 | Binary size benchmarks | Executable size |
| 11.06 | Startup benchmarks | Startup latency |
| 11.07 | Memory benchmarks | RAM and allocations |
| 11.08 | Execution benchmarks | Runtime performance |
| 11.09 | Compilation benchmarks | Build time and disk usage |
| 11.10 | Scalability benchmarks | Command/service count growth |
| 11.11 | Performance budgets | Measured absolute and relative limits |
| 11.12 | Regression prevention | CI performance thresholds |
| 11.13 | Platform compatibility | Linux, Windows, macOS |
| 11.14 | MSRV validation | Determine minimum Rust version |
| 11.15 | Real-world dogfooding | Build real applications |
| 11.16 | Public API review | Ergonomics and consistency |
| 11.17 | Documentation validation | Verify examples and guides |
| 11.18 | Release automation | Versioning and publication |
| 11.19 | Crate packaging | Publishable packages and dependencies |
| 11.20 | Alpha release | Initial crates.io publication |

## Completion gate

Documented, reproducible public alpha validated in real applications.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
