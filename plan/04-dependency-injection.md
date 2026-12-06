# Stage 04 — Dependency Injection

Status: planned. No dates or deadlines.

## Objective

Implement lazy DI with explicit ownership and declarative constructors.

## Dependencies and constraints

01.05–01.07; relevant 02 contracts and 03 adapters. Async portions coordinate with 05.03–05.05, 05.15; no dependency of container on commands. Crates: coconsole-container, coconsole-macros.

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links.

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

## Completion gate

Safe heterogeneous resolution without implicit clones, known deadlocks or duplicate successful singletons.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
