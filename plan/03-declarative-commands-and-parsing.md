# Stage 03 — Declarative Commands & Parsing

Status: in progress; original completion gate met for 03.01–03.17
(audited in #122), pinned addition 03.21 pending. No dates or
deadlines. Substage evidence is tracked in [Traceability](#traceability).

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

## Traceability

The Stage 03 implementation was audited in
[03-declarative-commands-audit.md](../docs/reviews/03-declarative-commands-audit.md)
(#109/#122), whose gate verdict for the minimal executable slice was
"gate met" (03.17). Its four findings were remediated after the audit:
naming (#117 → #126), public globals (#118 → #127), unsupported returns
executing first (#119 → #123), and macro-diagnostic CI coverage
(#120 → #124). IDs are stable: 03.18 exists only as the separate
benchmark slice below, and 03.19 has no substage row (left unassigned
rather than renumbering).

| Substage | State | Evidence |
| --- | --- | --- |
| 03.01 | implemented | Shared macro infrastructure (#87) |
| 03.02 | implemented | Declarative command attribute (#91) |
| 03.03 | implemented | Typed command descriptors (#89) |
| 03.04 | implemented | Declarative command signature analysis (#88) |
| 03.05 | implemented | Typed positional command arguments (#92) |
| 03.06 | implemented | Typed named options and explicit short flags (#93) |
| 03.07 | implemented | Derive and bind explicit argument groups (#94) |
| 03.08 | implemented | Named option defaults and constraints (#97); validation before binding (#99) |
| 03.09 | implemented | Effective command names and aliases (#126); audit finding #117 remediated |
| 03.10 | implemented | Explicit command composition (03.10) (#101) |
| 03.11 | implemented | Groups and nested subcommands (#104) |
| 03.12 | implemented | Standalone declarative root command (#105) |
| 03.13 | implemented | Global options across scopes (#106); public global flags (#127), audit finding #118 remediated |
| 03.14 | implemented | Declared command metadata adapted to Clap (#107) |
| 03.15 | implemented | Scoped help and version fast paths (#108); per-argument help-text source is Stage 09 work (09.09, #253 → #257) |
| 03.16 | implemented | Actionable declarative compilation errors (#110); exact-diagnostic CI gate (#124), audit finding #120 remediated |
| 03.17 | implemented | First integrated declarative facade fixture (#115), on synchronous execution (#113) and text-result normalization (#114); audit finding #119 remediated by #123 |
| 03.18 | evidence separate | Compilation-cost benchmark (#90, #116); [experiment 03-18](../experiments/03-18-macro-build-cost/README.md), POC-13 |
| 03.20 | implemented | Repeatable value flags (#300); `Vec<T>`/`Option<Vec<T>>` binding with metadata cardinality, tests in `crates/coconsole/tests/repeatable_value_flags.rs` |
| 03.21 | pending | Boolean negation pairs (#226); no negation declaration implementation merged |

## Completion gate

A real root or multi-command application works through the declarative public API, without complex services.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
