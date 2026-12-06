# Stage 00 — Project Foundation

Status: planned. No dates or deadlines.

## Objective

Prepare repository governance and technical foundations.

## Dependencies and constraints

None; references/ is the design input.

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 00.01 | Repository governance | Contribution and repository conventions |
| 00.02 | Architectural specifications | Formalize references/ agreements |
| 00.03 | Architecture decision records | Maintain approved ADRs |
| 00.04 | Workspace initialization | Initialize Cargo workspace |
| 00.05 | Crate boundaries | Define allowed dependencies and responsibilities |
| 00.06 | Licensing | Apply MIT OR Apache-2.0 |
| 00.07 | Development environment | Toolchain and development tools |
| 00.08 | Quality standards | Formatting, linting, complexity and code structure |
| 00.09 | Continuous integration | Initial CI pipeline |
| 00.10 | Agent development guidelines | AGENTS.md and coding-agent conventions |
| 00.11 | Issue management | Milestones, issues, subissues and dependencies |

## Completion gate

Repository ready for implementation without agents inventing conventions.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
