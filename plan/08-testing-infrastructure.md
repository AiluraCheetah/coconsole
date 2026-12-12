# Stage 08 — Testing Infrastructure

Status: planned. No dates or deadlines.

## Objective

Provide consumer-facing testing tools, distinct from internal framework tests.

## Dependencies and constraints

01.13 evidence reconciled at 01.16; per-substage slice map and gates in
[the test-standardization design](../docs/designs/standardizing-tests-and-stage-08-testing-tools.md)
(Unit 7). Crate: coconsole-testing (experimental until its freeze rule
passes). Framework tests exist and pass independently of this crate
from the first implementation commit (Layer A, Stage 00.08).

See [approved decisions](../references/decisions.md) and [master plan](README.md). Dependency notes are planning guidance, not existing GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 08.01 | Test application | Isolated test app |
| 08.02 | Command invocation | In-process execution |
| 08.03 | Container isolation | Independent test container |
| 08.04 | Declarative service overrides | Testing-only substitutions |
| 08.05 | Singleton isolation | No shared instances across tests |
| 08.06 | Input simulation | Simulated arguments and input |
| 08.07 | Output capture | Capture stdout and stderr |
| 08.08 | Result assertions | Results and exit codes |
| 08.09 | JSON assertions | Structured result validation |
| 08.10 | Environment isolation | No global environment mutation |
| 08.11 | Configuration fixtures | Temporary config |
| 08.12 | Filesystem isolation | Temporary files/directories |
| 08.13 | Async command testing | Test async commands |
| 08.14 | Lifecycle testing | Hooks and cancellation tests |
| 08.15 | Integration test utilities | Reusable utilities |
| 08.16 | Testing documentation | Guides and examples |

## Traceability

Testing infrastructure beyond ad-hoc suites is pending; every substage is pending until its issue lands. The standardization design is noted where it applies and does not by itself implement any substage.

| Substage | Issue | State | Evidence |
| --- | --- | --- | --- |
| 08.01 | — | pending | — |
| 08.02 | — | pending | — |
| 08.03 | — | pending | — |
| 08.04 | — | pending | POC-09 isolation evidence; fixture API not selected |
| 08.05 | — | pending | POC-09 isolation evidence |
| 08.06 | — | pending | — |
| 08.07 | — | pending | — |
| 08.08 | — | pending | — |
| 08.09 | — | pending | — |
| 08.10 | — | pending | POC-09 isolation evidence |
| 08.11 | — | pending | — |
| 08.12 | — | pending | POC-09 isolation evidence |
| 08.13 | — | pending | — |
| 08.14 | — | pending | Hooks/cancellation landed in Stage 05; test utilities pending |
| 08.15 | — | pending | Standardization design noted; checker implementation is pending |
| 08.16 | — | pending | — |

## Amendment — framework QA infrastructure

The consumer-facing substages above remain pending. Separately, the
framework's own QA toolchain (feature matrix, property tests,
dependency policy, fitness functions, coverage/mutation baselines)
is implemented and documented in
[references/qa-toolchain.md](../references/qa-toolchain.md); it does
not by itself deliver any substage below.

## Completion gate

Commands, services, configuration and output can be tested with isolated application resources.

All relevant tests, documentation, dependency checks, portability and performance evidence must accompany the work. See [work management](work-management.md).
