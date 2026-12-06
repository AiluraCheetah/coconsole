# Stage 05 — Application Runtime & Lifecycle

Status: planned. No dates or deadlines.

## Objective

Coordinate execution, DI, hooks, runtime and persistent applications.

## Dependencies and constraints

01.07–01.08; 02.05–02.08; relevant 03 and 04 slices. Coordinate 05.19 with 06.18. Consumer owns loops; no supervisor.

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 05.01 | Application composition | Compose applications |
| 05.02 | Synchronous executor | Sync execution engine |
| 05.03 | Asynchronous executor | Async execution engine |
| 05.04 | Tokio integration | Optional current_thread runtime |
| 05.05 | Multithread runtime | Declarative opt-in |
| 05.06 | Execution validation | Reject async dependencies in sync contexts |
| 05.07 | Execution context | Internal execution context |
| 05.08 | Hook descriptors | Hook representation |
| 05.09 | Hook macros | Annotated hook functions |
| 05.10 | Before hooks | Pre-execution validation |
| 05.11 | After hooks | Observe results |
| 05.12 | Finally hooks | Finalization and cleanup |
| 05.13 | Failure propagation | Primary and secondary errors |
| 05.14 | Fast execution paths | Help/version/introspection without business initialization |
| 05.15 | Cancellation primitives | Cooperative cancellation |
| 05.16 | Signal handling | Portable signals |
| 05.17 | Graceful shutdown | Orderly shutdown |
| 05.18 | Persistent applications | Worker/daemon primitives |
| 05.19 | Lifecycle integration | Execution, DI, hooks and finalization |

## Completion gate

Consistent sync, async and persistent execution; synchronous apps need no Tokio.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
