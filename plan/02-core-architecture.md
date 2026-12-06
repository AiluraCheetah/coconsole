# Stage 02 — Core Architecture

Status: planned. No dates or deadlines.

## Objective

Implement minimal technology-independent contracts in coconsole-core.

## Dependencies and constraints

00.04–00.05; relevant 01 POCs. Core: no Clap, Tokio or facade dependency.

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 02.01 | Application contracts | Fundamental application contracts |
| 02.02 | Command contracts | Command representation |
| 02.03 | Metadata contracts | Canonical metadata |
| 02.04 | Argument contracts | Inputs and constraints |
| 02.05 | Error model | Typed errors and classification |
| 02.06 | Execution contracts | Separate sync/async contracts |
| 02.07 | Result contracts | Result normalization |
| 02.08 | Lifecycle contracts | Lifecycle boundaries |
| 02.09 | Capability boundaries | Optional capability contracts |
| 02.10 | Internal API | Technical contracts for generated code |
| 02.11 | Core architecture validation | Dependency and footprint checks |

## Completion gate

Core builds and is tested without depending on Clap, Tokio or the facade.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
