# Stage 00 — Project Foundation

Status: complete. No dates or deadlines. Substage evidence is tracked in
[Traceability](#traceability).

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

## Traceability

States reflect merged work linked from this repository. The
foundation issue mapping and blockers are preserved in
[GitHub work](../docs/planning/github-work.md); evidence below is the
merged delivery for each substage.

| Substage | Issue | State | Evidence |
| --- | --- | --- | --- |
| 00.01 | #1 | implemented | Repository governance standard adopted (#12) |
| 00.02 | #2 | implemented | Architectural specification formalized (#13) |
| 00.03 | #3 | implemented | Architecture decision records established (#14) |
| 00.04 | #7 | implemented | Cargo workspace scaffolded (#18); tooling crate excluded from the workspace |
| 00.05 | #4 | implemented | Workspace dependency boundaries specified (#15); enforced by [check_architecture.py](../scripts/check_architecture.py) |
| 00.06 | #5 | implemented | MIT OR Apache-2.0 dual license applied (#16) |
| 00.07 | #6 | implemented | Pinned stable Rust toolchain (#17) |
| 00.08 | #8 | implemented | Rust quality baseline enforced (#19); test-organization standard in [docs/quality.md](../docs/quality.md) with compliance checker `scripts/check_test_organization.py` (Layer A, continuous) |
| 00.09 | #9 | implemented | Cross-platform Rust CI established (#20) |
| 00.10 | #10 | implemented | Agent instructions completed (#21) |
| 00.11 | #11 | implemented | Foundation milestones and issue dependencies established (#22) |

## Completion gate

Repository ready for implementation without agents inventing conventions.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
