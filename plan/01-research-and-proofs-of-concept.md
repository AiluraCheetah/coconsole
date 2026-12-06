# Stage 01 — Research & Proofs of Concept

Status: planned. No dates or deadlines.

## Objective

Validate approved behavior before committing to production implementations.

## Dependencies and constraints

00.02, 00.04, 00.05, 00.07; POCs run independently. Keep prototypes isolated; do not automatically promote experimental code to production.

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 01.01 | Procedural macros | Code generation, hygiene and diagnostics |
| 01.02 | Command descriptors | Preserve functions and generate registrable descriptors |
| 01.03 | Heterogeneous signatures | Arguments, flags and injected dependencies |
| 01.04 | Clap integration | Parsing, groups and global flags |
| 01.05 | Dependency ownership | T, Arc<T>, Arc<dyn Trait> |
| 01.06 | Container concurrency | Cycles, cancellation, concurrent initialization and retry |
| 01.07 | Execution models | Separate sync and async |
| 01.08 | Lifecycle hooks | Ordering, failure and interruption |
| 01.09 | Output normalization | Trait coherence and heterogeneous returns |
| 01.10 | Canonical metadata | Parser, help and introspection parity |
| 01.11 | Configuration engine | Figment versus own loader |
| 01.12 | TOML persistence | Atomic writes, locking, document preservation |
| 01.13 | Testing isolation | Overrides and isolated resources |
| 01.14 | Performance baselines | Reproducible equivalent baselines |
| 01.15 | Cross-platform feasibility | Linux, Windows, macOS |
| 01.16 | Research consolidation | Record findings and resulting decisions |

## Completion gate

Evidence for fundamental contracts and justified technology choices; unresolved risks explicitly recorded.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
