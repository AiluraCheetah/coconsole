# Stage 10 — Coconsole CLI & Developer Tooling

Status: planned. No dates or deadlines.

## Objective

Build official scaffolding using Coconsole itself.

## Dependencies and constraints

03.17 plus relevant 04–09 slices. Crate: coconsole-cli; not a normal runtime dependency. No package updater duplicating Cargo.

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 10.01 | CLI bootstrap | Initialize coconsole-cli |
| 10.02 | CLI conventions | Names, inputs, flags, aliases |
| 10.03 | Project templates | Official templates |
| 10.04 | Minimal project generation | Root command apps |
| 10.05 | Standard project generation | Multi-command apps |
| 10.06 | Command generation | Generate commands |
| 10.07 | Service generation | Generate transients |
| 10.08 | Singleton generation | Generate singletons |
| 10.09 | Hook generation | Generate hooks |
| 10.10 | Configuration generation | Typed config and TOML |
| 10.11 | Test generation | Generate tests |
| 10.12 | Registration assistance | Safely incorporate descriptors |
| 10.13 | Feature configuration | Optional capabilities |
| 10.14 | Agent project instructions | Generate agent instructions |
| 10.15 | Project diagnostics | Project verification |
| 10.16 | Filesystem safety | Prevent accidental overwrites |
| 10.17 | Generated project validation | Compile and test generated apps |

## Traceability

`coconsole-cli` is still a stub that prints a not-implemented message; every substage is pending until its issue lands.

| Substage | Issue | State | Evidence |
| --- | --- | --- | --- |
| 10.01 | — | pending | CLI binary exists as scaffold stub only |
| 10.02 | — | pending | — |
| 10.03 | — | pending | — |
| 10.04 | — | pending | — |
| 10.05 | — | pending | — |
| 10.06 | — | pending | — |
| 10.07 | — | pending | — |
| 10.08 | — | pending | — |
| 10.09 | — | pending | — |
| 10.10 | — | pending | — |
| 10.11 | — | pending | — |
| 10.12 | — | pending | — |
| 10.13 | — | pending | — |
| 10.14 | — | pending | — |
| 10.15 | — | pending | — |
| 10.16 | — | pending | — |
| 10.17 | — | pending | — |

## Completion gate

Generate a new app and its components, then compile it without unnecessary manual configuration.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
