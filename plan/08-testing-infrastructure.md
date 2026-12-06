# Stage 08 — Testing Infrastructure

Status: planned. No dates or deadlines.

## Objective

Provide consumer-facing testing tools, distinct from internal framework tests.

## Dependencies and constraints

01.13; relevant 03–07 slices. Crate: coconsole-testing. Framework tests required from first implementation commit.

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 08.01 | Test application | Isolated test app |
| 08.02 | Command invocation | In-process execution |
| 08.03 | Container isolation | Independent test container |
| 08.04 | Declarative service overrides | Testing-only substitutions |
| 08.05 | Singleton isolation | No shared instances across tests |
| 08.06 | Input simulation | Simulated arguments and input |
| 08.07 | Output capture | Capture stdout and stderr |
| 08.08 | Result assertions | Results and exit codes |
| 08.09 | JSON assertions | Structured result validation |
| 08.10 | Environment isolation | No global environment mutation |
| 08.11 | Configuration fixtures | Temporary config |
| 08.12 | Filesystem isolation | Temporary files/directories |
| 08.13 | Async command testing | Test async commands |
| 08.14 | Lifecycle testing | Hooks and cancellation tests |
| 08.15 | Integration test utilities | Reusable utilities |
| 08.16 | Testing documentation | Guides and examples |

## Completion gate

Commands, services, configuration and output can be tested with isolated application resources.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
