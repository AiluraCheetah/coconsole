# Architecture decision records

These records preserve the approved design and the history of alternatives.
The original [decision register](../../references/decisions.md) is the source
for the initial import. This register records decisions; precedence rules
live in the [normative specification's Precedence
subsection](../specifications/README.md#precedence). An ADR explains why a
decision exists. It is not a prototype report.

- [Change and supersession process](change-process.md)
- [ADR template](template.md)
- [Historical alternatives](historical-alternatives.md)
- [Pending experiments and their evidence requirements](../specifications/open-evidence.md)

## Accepted baseline

The initial 26 IDs match the original register; subsequent decisions extend it
(ADR-29 records the 06.15 caller-flag cell under ADR-16; the Stage 08 isolation
inventory is proposed as ADR-30 below — the design's earlier ADR-28 reservation
was taken by the machine-error proposal). “Accepted” is a design status, not an
assertion of implementation, compilation, test, or benchmark results.

| ID | Decision | Status | Requirement |
| --- | --- | --- | --- |
| [ADR-01](ADR-01.md) | Declarative public component API | Accepted | [SPEC-01](../specifications/commands.md#spec-01) |
| [ADR-02](ADR-02.md) | Explicit composition and generated descriptors | Accepted | [SPEC-02](../specifications/commands.md#spec-02) |
| [ADR-03](ADR-03.md) | Effective command names | Accepted | [SPEC-03](../specifications/commands.md#spec-03) |
| [ADR-04](ADR-04.md) | Argument sources and grouped signatures | Accepted | [SPEC-04](../specifications/commands.md#spec-04) |
| [ADR-05](ADR-05.md) | Root applications | Accepted | [SPEC-05](../specifications/commands.md#spec-05) |
| [ADR-06](ADR-06.md) | Initial handler signature boundary | Accepted | [SPEC-06](../specifications/commands.md#spec-06) |
| [ADR-07](ADR-07.md) | Clap and CLI option conventions | Accepted | [SPEC-07](../specifications/commands.md#spec-07) |
| [ADR-08](ADR-08.md) | Annotated service constructors | Accepted | [SPEC-08](../specifications/dependency-injection.md#spec-08) |
| [ADR-09](ADR-09.md) | Transient and singleton ownership | Accepted | [SPEC-09](../specifications/dependency-injection.md#spec-09) |
| [ADR-10](ADR-10.md) | Hybrid dependency validation | Accepted | [SPEC-10](../specifications/dependency-injection.md#spec-10) |
| [ADR-11](ADR-11.md) | Freeze and explicit replacement | Accepted | [SPEC-11](../specifications/dependency-injection.md#spec-11) |
| [ADR-12](ADR-12.md) | Singleton retry and cycle detection | Accepted | [SPEC-12](../specifications/dependency-injection.md#spec-12) |
| [ADR-13](ADR-13.md) | Separate sync and async execution | Accepted | [SPEC-13](../specifications/runtime-and-io.md#spec-13) |
| [ADR-14](ADR-14.md) | Cooperative cancellation and Rust panic behavior | Accepted | [SPEC-14](../specifications/runtime-and-io.md#spec-14) |
| [ADR-15](ADR-15.md) | Annotated lifecycle hooks | Accepted | [SPEC-15](../specifications/runtime-and-io.md#spec-15) |
| [ADR-16](ADR-16.md) | Console facade and stream roles | Accepted | [SPEC-16](../specifications/runtime-and-io.md#spec-16) |
| [ADR-17](ADR-17.md) | Return values, JSON and exit status | Accepted | [SPEC-17](../specifications/runtime-and-io.md#spec-17) |
| [ADR-18](ADR-18.md) | TOML and configuration boundaries | Accepted | [SPEC-18](../specifications/configuration.md#spec-18) |
| [ADR-19](ADR-19.md) | Layered configuration and environment | Accepted | [SPEC-19](../specifications/configuration.md#spec-19) |
| [ADR-20](ADR-20.md) | Safe TOML editing | Accepted | [SPEC-20](../specifications/configuration.md#spec-20) |
| [ADR-21](ADR-21.md) | Canonical human and machine metadata | Accepted | [SPEC-21](../specifications/quality-and-packaging.md#spec-21) |
| [ADR-22](ADR-22.md) | Workspace and feature boundaries | Accepted | [SPEC-22](../specifications/quality-and-packaging.md#spec-22) |
| [ADR-23](ADR-23.md) | Persistent application boundary | Accepted | [SPEC-23](../specifications/runtime-and-io.md#spec-23) |
| [ADR-24](ADR-24.md) | Isolated application testing | Accepted | [SPEC-24](../specifications/quality-and-packaging.md#spec-24) |
| [ADR-25](ADR-25.md) | Evidence-based performance budgets | Accepted | [SPEC-25](../specifications/quality-and-packaging.md#spec-25) |
| [ADR-26](ADR-26.md) | Platform, release, licensing and MSRV | Accepted | [SPEC-26](../specifications/quality-and-packaging.md#spec-26) |
| [ADR-27](ADR-27.md) | Root-bound immutable prompt provider | Accepted | [SPEC-27](../specifications/runtime-and-io.md#spec-27) |
| [ADR-28](ADR-28.md) | Structured machine error document | Accepted | [SPEC-17](../specifications/runtime-and-io.md#spec-17) |
| [ADR-29](ADR-29.md) | Noninteractive Console reads | Accepted | [SPEC-16](../specifications/runtime-and-io.md#spec-16) |

## Proposed

| ID | Decision | Status | Requirement |
| --- | --- | --- | --- |
| [ADR-30](ADR-30.md) | Test global-state isolation inventory | Proposed | [SPEC-24](../specifications/quality-and-packaging.md#spec-24) |
| [ADR-31](ADR-31.md) | Clap parity for `--json` repeats and styled help | Proposed | [SPEC-16](../specifications/runtime-and-io.md#spec-16) |
| [ADR-32](ADR-32.md) | Output failure handling per stream and platform | Proposed | [SPEC-17](../specifications/runtime-and-io.md#spec-17) |
| [ADR-33](ADR-33.md) | Configuration engine behind a stamped-source wrapper | Proposed | [SPEC-18](../specifications/configuration.md#spec-18), [SPEC-19](../specifications/configuration.md#spec-19) |
