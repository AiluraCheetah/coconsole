# Stage 07 — Configuration & Environment

Status: planned. No dates or deadlines.

## Objective

Implement typed TOML configuration, environment and safe persistence.

## Dependencies and constraints

01.11–01.12, 01.15; config implementation independent of parser/runtime, 07.22 needs DI. Crate: coconsole-config.

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 07.01 | Configuration engine selection | Apply comparative POC result |
| 07.02 | Typed configuration | Rust configuration types |
| 07.03 | Configuration declarations | Declarative framework integration |
| 07.04 | TOML loading | Read and deserialize |
| 07.05 | Default configuration | Default values |
| 07.06 | User configuration | Global user settings |
| 07.07 | Project configuration | Local settings |
| 07.08 | Environment abstraction | Environment service |
| 07.09 | Environment mapping | Map variables to config |
| 07.10 | Explicit overrides | Invocation overrides |
| 07.11 | Configuration merging | Precedence, recursive tables and array replacement |
| 07.12 | Configuration validation | Validation and diagnostics |
| 07.13 | Configuration provenance | Effective value sources |
| 07.14 | Application paths | Native platform directories |
| 07.15 | Dotenv integration | Optional isolated .env loading |
| 07.16 | Configuration store | Separate effective loading from persistence |
| 07.17 | TOML document preservation | Comments, format, unknown fields |
| 07.18 | Atomic persistence | Safe replacement where supported |
| 07.19 | Cross-process locking | Lock read-modify-write transactions |
| 07.20 | Invalid configuration handling | Do not mutate invalid files |
| 07.21 | Secret handling | Prevent accidental persistence/disclosure |
| 07.22 | Configuration injection | Integrate DI |
| 07.23 | Configuration integration tests | End-to-end validation |

## Traceability

Configuration work has not started (the config crate is a scaffold only); every substage is pending until its issue lands. Engine/dotenv selection remains the POC-07 decision tracked in the open-evidence register.

| Substage | Issue | State | Evidence |
| --- | --- | --- | --- |
| 07.01 | — | pending | POC-07 decision pending (ADR-18) |
| 07.02 | — | pending | — |
| 07.03 | — | pending | — |
| 07.04 | — | pending | — |
| 07.05 | — | pending | — |
| 07.06 | — | pending | — |
| 07.07 | — | pending | — |
| 07.08 | — | pending | — |
| 07.09 | — | pending | — |
| 07.10 | — | pending | — |
| 07.11 | — | pending | — |
| 07.12 | — | pending | — |
| 07.13 | — | pending | — |
| 07.14 | — | pending | — |
| 07.15 | — | pending | Dotenv precedence pending (ADR-18) |
| 07.16 | — | pending | — |
| 07.17 | — | pending | POC-08 persistence evidence (Linux only) |
| 07.18 | — | pending | POC-08 durability clause pending (ADR-20) |
| 07.19 | — | pending | POC-08 durability clause pending (ADR-20) |
| 07.20 | — | pending | — |
| 07.21 | — | pending | Shared secret handling with 06.16 |
| 07.22 | — | pending | — |
| 07.23 | — | pending | — |

## Completion gate

Load, merge, inspect and edit TOML safely, with typed portable behavior.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
