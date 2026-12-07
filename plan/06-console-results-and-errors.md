# Stage 06 — Console, Results & Errors

Status: planned. No dates or deadlines.

## Objective

Provide terminal I/O and predictable human/machine results.

## Dependencies and constraints

01.09; 02.05, 02.07; coordinate 03.17 and 05.19. Advanced prompts/tables/spinners/progress deferred as optional capabilities.

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 06.01 | Input abstraction | Input interface |
| 06.02 | Output abstraction | Output interface |
| 06.03 | Stream management | stdin/stdout/stderr |
| 06.04 | Console facade | Composed Console; reserve root-only immutable optional prompt provider boundary (ADR-27) |
| 06.05 | Text messages | Info, warnings and errors |
| 06.06 | Terminal capabilities | Terminal and pipe detection |
| 06.07 | ANSI styling | Text colors and styles |
| 06.08 | Native command returns | (), String, ExitCode, compatible Result<T,E> |
| 06.09 | Custom command outputs | CommandOutput trait |
| 06.10 | Output derive | Optional custom output derive |
| 06.11 | JSON serialization | Direct JSON success data |
| 06.12 | Structured errors | Machine errors on stderr |
| 06.13 | Machine output protocol | Framing and diagnostic separation |
| 06.14 | Exit code management | Standard and custom exit codes |
| 06.15 | Noninteractive execution | Avoid waiting for unavailable human input |
| 06.16 | Secret redaction | Prevent sensitive disclosure |
| 06.17 | Output failure handling | Broken pipes and write errors |
| 06.18 | Output integration | Integrate lifecycle and results |

## Prompt provider boundary

Preserve the root-only immutable provider contract in the Console facade and noninteractive policy. Do not implement Inquire or advanced prompts in Stage 06; Stage 12 owns the optional provider implementation and conformance suite. No runtime provider replacement or parser coupling.

## Completion gate

Pipeline-safe output, structured errors and valid JSON when framework APIs are used.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
