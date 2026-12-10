# Stage 09 — Human & AI Developer Experience

Status: planned. No dates or deadlines.

## Objective

Expose consistent human help and machine-readable discovery.

## Dependencies and constraints

01.10, 02.03, 03.14–03.16, 05.14, 06.11–06.15; documentation/examples start earlier. Skills/MCP and advanced effect metadata deferred.

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 09.01 | Documentation metadata | Extract documentation from declarations (per-argument help text is author-declared metadata under 09.09, not extracted documentation) |
| 09.02 | Effective command metadata | Metadata after composition |
| 09.03 | Command introspection | Discover available commands |
| 09.04 | JSON introspection | Basic machine metadata |
| 09.05 | Schema versioning | Independent schema version |
| 09.06 | JSON Schema integration | Optional schemas |
| 09.07 | Custom validation representation | Mark nonrepresentable constraints |
| 09.08 | Metadata consistency | Clap behavior parity, including did-you-mean suggestions for unknown flags/subcommands on every parser path (root and nested) and consistent value-name casing in help/error rendering |
| 09.09 | Human-readable help | Consistent help, including rendering author-declared per-argument help text from `#[arg(help = "...")]` / `#[flag(help = "...")]` (#253) |
| 09.10 | Shell completion | Metadata-based completion |
| 09.11 | Agent execution conventions | Automation contracts |
| 09.12 | Diagnostic improvements | Actionable diagnostics |
| 09.13 | Canonical examples | Compiled examples |
| 09.14 | API documentation | Rustdoc |
| 09.15 | Developer guides | Progressive guides, including the recommended consumer release profile (`strip`/`lto`/`codegen-units`) with measured size/build trade-offs |
| 09.16 | Agent compatibility validation | Discovery and automated execution tests |

## Traceability

09.09 is implemented (#253/#257); every other substage is pending until its issue lands.

| Substage | Issue | State | Evidence |
| --- | --- | --- | --- |
| 09.01 | — | pending | Per-argument help text is 09.09, not extraction |
| 09.02 | — | pending | — |
| 09.03 | — | pending | — |
| 09.04 | — | pending | — |
| 09.05 | — | pending | — |
| 09.06 | — | pending | — |
| 09.07 | — | pending | — |
| 09.08 | — | pending | — |
| 09.09 | [#253](https://github.com/ailuracollective/coconsole/issues/253) | implemented | Per-argument help text implemented in [#257](https://github.com/ailuracollective/coconsole/pull/257) |
| 09.10 | — | pending | — |
| 09.11 | — | pending | — |
| 09.12 | — | pending | — |
| 09.13 | — | pending | — |
| 09.14 | — | pending | — |
| 09.15 | — | pending | — |
| 09.16 | — | pending | — |

## Completion gate

Agents can discover commands, understand inputs and invoke them without ambiguous textual inference.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
