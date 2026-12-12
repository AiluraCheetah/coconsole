# Coconsole — Development master plan

Status: proposed work breakdown, based on the approved design in [references/](../references/README.md). No calendar dates or deadlines. Progress is driven by verified deliverables and dependencies. This plan is not evidence of implementation or existing issues.

## Stages through public alpha

| Stage | Scope | Substages |
| --- | --- | ---: |
| 00 | [Project Foundation](00-project-foundation.md) | 11 |
| 01 | [Research & Proofs of Concept](01-research-and-proofs-of-concept.md) | 16 |
| 02 | [Core Architecture](02-core-architecture.md) | 11 |
| 03 | [Declarative Commands & Parsing](03-declarative-commands-and-parsing.md) | 19 |
| 04 | [Dependency Injection](04-dependency-injection.md) | 26 |
| 05 | [Application Runtime & Lifecycle](05-application-runtime-and-lifecycle.md) | 21 |
| 06 | [Console, Results & Errors](06-console-results-and-errors.md) | 18 |
| 07 | [Configuration & Environment](07-configuration-and-environment.md) | 23 |
| 08 | [Testing Infrastructure](08-testing-infrastructure.md) | 16 |
| 09 | [Human & AI Developer Experience](09-human-and-ai-developer-experience.md) | 16 |
| 10 | [Coconsole CLI & Developer Tooling](10-coconsole-cli-and-developer-tooling.md) | 17 |
| 11 | [Quality, Dogfooding & Public Release](11-quality-dogfooding-and-public-release.md) | 20 |
| **Total** | **12 stages** | **214** |

## Supporting documents

- [Dependency and execution strategy](dependencies.md)
- [Work management and quality gates](work-management.md)
- [Post-MVP roadmap](post-mvp.md)

## Planning rules

- Stage = candidate milestone; substage = candidate parent issue; implementation tasks = subissues where needed. Do not create all implementation issues before the relevant POCs.
- The stage numbers are identifiers, not strict waterfall ordering. Independent slices may proceed once their actual prerequisites are validated.
- Internal tests, docs, security, portability, feature checks, performance measurement, and test organization (Stage 00.08 standard, applied per crate and audited at Stage 11) are continuous responsibilities.
- Approved architecture is authoritative; reopening an approved contract requires technical evidence and a documented decision.
- Every stage with implementation work ends with a mandatory consolidation/audit issue. It verifies preceding issues against integrated code and evidence, audits dead/repeated/incomplete/over-engineered code and architectural compliance, and creates separate remediation issues for every actionable finding. A stage is not consolidated until findings are tracked.
- No public manual component API, TUI, mandatory async runtime or speculative expansion.

The detailed issue graph and acceptance criteria are established during refinement of each stage.
