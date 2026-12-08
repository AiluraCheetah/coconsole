# Dependency and execution strategy

No dates. Arrows mean typical integration prerequisites, not a prohibition on parallel work or a demand that every item in a stage be complete.

~~~mermaid
graph TD
  S00[00 Foundation] --> S01[01 POCs]
  S01 --> S02[02 Core]
  S02 --> S03[03 Commands]
  S02 --> S04[04 DI]
  S03 --> S05[05 Runtime]
  S04 --> S05
  S02 --> S06[06 I/O]
  S01 --> S07[07 Config]
  S04 --> S07
  S05 --> S08[08 Test tooling]
  S06 --> S08
  S07 --> S08
  S03 --> S09[09 Human and AI]
  S06 --> S09
  S08 --> S10[10 CLI tooling]
  S09 --> S10
  S10 --> S11[11 Release]
~~~

## Parallel work and integration slices

- Foundation and the relevant POCs enable core contracts, not every POC must finish first.
- Macro infrastructure and service descriptors can proceed in parallel once shared contracts are known.
- Stage 03.17 requires a minimal synchronous executor and basic result/output slices from stages 05/06, not their full completion.
- Async DI (04.12–04.16) and optional async execution (05.03–05.05, 05.15) require coordinated integration. Keep one owner per shared contract and avoid circular issue blockers.
- Core I/O/result contracts may be implemented early; final lifecycle/output integration (05.19, 06.18) is coordinated. Resolve output finalization before promising successful output.
- Config loader and persistence may proceed independently after their POCs; only injection requires the DI integration.
- Test utilities can begin with minimal app execution. Framework tests must exist throughout, independently of stage 08.
- Human help, examples, agent metadata design and performance measurement begin with their relevant implementation, not at the end.

## Mandatory stage consolidation

Each implementation stage ends with a dedicated consolidation issue. It verifies every preceding issue against the integrated code and evidence; audits dead code, repetition, unnecessary abstractions, incomplete/incorrect behavior, errors, over-engineering, tests, documentation and architectural compliance; and creates one specific follow-up issue per independently actionable finding. Findings must not remain only in an audit report. The stage plan must link the audit issue and every remediation issue. See [Stage 05.20 / #195](05-application-runtime-and-lifecycle.md#required-issue-references) as the explicit Stage 05 contract.

## Issue dependencies

Use explicit blocked-by relationships at substage/task level. Record technical prerequisites, distinguish hard blockers from coordination, and avoid cyclic blockers. Actual issue IDs are assigned when issues exist; none are asserted here.
