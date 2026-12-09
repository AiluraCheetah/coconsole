# Stage 03 — Declarative Commands & Parsing

Status: planned. No dates or deadlines.

## Objective

Implement declarative commands, procedural macros and Clap integration.

## Dependencies and constraints

01.01–01.04, 01.10; 02.01–02.04, 02.10. Minimal execution/output slices from 05/06 required for 03.17. Crates: coconsole-macros, coconsole-core, coconsole.

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 03.01 | Macro infrastructure | Shared macro infrastructure |
| 03.02 | Command attribute | #[command] |
| 03.03 | Descriptor generation | Generated descriptors |
| 03.04 | Signature analysis | Parameters and return types |
| 03.05 | Positional arguments | #[arg] |
| 03.06 | Named options | #[flag] |
| 03.07 | Grouped arguments | #[derive(Args)] and #[args] |
| 03.08 | Argument constraints | Defaults, validation and constraints |
| 03.09 | Naming conventions | Inference, overrides and aliases |
| 03.10 | Command registration | Explicit descriptor registration |
| 03.11 | Command hierarchy | Groups and nested subcommands |
| 03.12 | Root commands | Applications without subcommands |
| 03.13 | Global options | Global flags and collision detection |
| 03.14 | Clap adapter | Metadata-to-parser transformation |
| 03.15 | Built-in commands and options | Help, version and reserved conventions; per-argument help-text source is specified under 09.09 (#253) |
| 03.16 | Compile-time diagnostics | Actionable compilation errors |
| 03.17 | Declarative facade | First working declarative application |
| 03.20 | Repeatable value flags | Repeated occurrences for `Vec<T>` or equivalent repeated-occurrence flags, with metadata cardinality and consistent parser/help behavior ([#219](https://github.com/ailuracollective/coconsole/issues/219) remainder) |
| 03.21 | Boolean negation pairs | First-class `--flag`/`--no-flag` declarations with both-present conflict handling and explicit-vs-absent provenance for later configuration precedence ([#226](https://github.com/ailuracollective/coconsole/issues/226)) |

## Completion gate

A real root or multi-command application works through the declarative public API, without complex services.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
