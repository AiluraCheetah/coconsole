# Dependency and execution strategy

No dates. Arrows mean typical integration prerequisites, not a prohibition on parallel work or a demand that every item in a stage be complete.

```mermaid
graph TD
  S00[00 Foundation] --> S01[01 POCs]
  S01 --> S02[02 Core]
  S02 --> S03[03 Commands]
  S02 --> S04[04 DI]
  S03 --> S05[05 Runtime]
  S04 --> S05
  S02 --> S06[06 I/O]
  S01 --> S07[07 Config]
  S01 --> S08[08 Test tooling]
  S04 --> S07
  S05 --> S08[08 Test tooling]
  S06 --> S08
  S07 --> S08
  S03 --> S09[09 Human and AI]
  S06 --> S09
  S08 --> S10[10 CLI tooling]
  S09 --> S10
  S10 --> S11[11 Release]
```

## Parallel work and integration slices

- Foundation and the relevant POCs enable core contracts; completion of every POC is not a prerequisite.
- Macro infrastructure and service descriptors proceed in parallel once shared contracts are known.
- Stage 03.17 requires a minimal synchronous executor and basic result/output slices from stages 05/06, not their full completion.
- Async DI (04.12–04.16) and optional async execution (05.03–05.05, 05.15) require coordinated integration, with one owner per shared contract and no circular issue blockers.
- Core I/O/result contracts are implemented early; final lifecycle/output integration (05.19, 06.18) is coordinated, with output finalization resolved before successful output is promised.
- Config loader and persistence proceed independently after their POCs; only injection requires the DI integration.
- Test utilities begin with minimal app execution. Framework tests exist throughout, independently of stage 08. Arrows above are stage-level only: S08 edges gate Layer B (consumer testing tools) slices; Layer A test organization is a continuous Stage 00.08 responsibility and is not gated on S08.
- Human help, examples, agent metadata design and performance measurement begin with their relevant implementation, not at the end.

## Mandatory stage consolidation

Each implementation stage ends with a consolidation issue per the [Planning rules](README.md#planning-rules) in the master plan; see [Stage 05.20 / #195](05-application-runtime-and-lifecycle.md#required-issue-references) as the explicit Stage 05 contract.

## Issue dependencies

Use explicit blocked-by relationships at substage/task level. Record technical prerequisites, distinguish hard blockers from coordination, and avoid cyclic blockers. Actual issue IDs are assigned when issues exist; none are asserted here.
