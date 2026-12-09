# Stage 02 — Core Architecture

Status: complete. No dates or deadlines. Substage evidence is tracked in
[Traceability](#traceability).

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

## Traceability

States reflect merged implementation in `coconsole-core`. The crate
declares no dependencies of its own
([Cargo.toml](../crates/coconsole-core/Cargo.toml)), satisfying the
no-Clap/no-Tokio/no-facade constraint; dependency and footprint
verification is 02.11.

| Substage | State | Evidence |
| --- | --- | --- |
| 02.01 | implemented | Application composition contracts (#74) |
| 02.02 | implemented | Parser-neutral command contracts (#77); `command.rs` |
| 02.03 | implemented | Canonical command metadata contracts (#78); `metadata.rs` |
| 02.04 | implemented | Parser-neutral argument contracts (#79, issue #66) |
| 02.05 | implemented | Typed core error and usage categories (#80); `error.rs` |
| 02.06 | implemented | Distinct sync and async execution contracts (#81) |
| 02.07 | implemented | Normalized command result contracts (#82); `outcome.rs` |
| 02.08 | implemented | Command lifecycle boundaries (#83); `lifecycle.rs` |
| 02.09 | implemented | Optional capability boundaries (#84); `capability.rs` |
| 02.10 | implemented | Hidden generated-code command contract exposed (#85) |
| 02.11 | implemented | Core architecture and dependency footprint verified (#86, issue #73) |

## Completion gate

Core builds and is tested without depending on Clap, Tokio or the facade.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
