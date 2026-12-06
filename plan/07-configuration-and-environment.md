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

## Completion gate

Load, merge, inspect and edit TOML safely, with typed portable behavior.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
