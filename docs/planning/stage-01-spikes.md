# Stage 01 spike briefs

Reviewable issue briefs for the [Stage 01 plan](../../plan/01-research-and-proofs-of-concept.md). Reuse matching plan IDs in GitHub. These describe experiments and evidence, not completed POCs or approved implementation proposals.

## 01.01: Procedural macro hygiene

### Context

Stage 01.01 investigates procedural macro hygiene before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.01 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Check the original function is callable; demonstrate cfg-disabled declaration and dependency rename; record any unsupported signature diagnostics.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-01 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-01)

### Question

Can annotated functions preserve ordinary calls while emitting usable adapters under cfg, re-exports, visibility changes and renamed dependencies?

### Deliverable

Compile-pass and compile-fail fixtures, span diagnostics and a reproducible command for each case.

## 01.02: Command descriptor representation

### Context

Stage 01.02 investigates command descriptor representation before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.02 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Capture effective names and descriptor lifetimes after explicit composition; record static versus dynamic fields and allocation tradeoffs.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-01 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-01)

### Question

Which descriptor representation keeps metadata static where possible while permitting explicit composition and runtime overrides?

### Deliverable

Compare at least two feasible representations and show a root and grouped registration with the original function preserved.

## 01.03: Heterogeneous handler parameters

### Context

Stage 01.03 investigates heterogeneous handler parameters before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.03 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Show direct and grouped inputs, unannotated injection and failure cases for unsupported generics or borrowed dependency parameters.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-01 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-01)

### Question

Can generated adapters discriminate positionals, flags, grouped inputs and injected types across supported signatures without a universal bag?

### Deliverable

A fixture matrix with typed input extraction, injection and unsupported signatures, plus an adapter recommendation.

## 01.04: Clap scope and hierarchy

### Context

Stage 01.04 investigates clap scope and hierarchy before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.04 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Document global flags before/after the subcommand, scoped aliases, rejected collisions and unresolved root/subcommand coexistence.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-01 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-01)

### Question

What Clap rules make root/grouped global options and explicit names deterministic without silent collisions?

### Deliverable

A parser fixture and compatibility table for root-only, nested commands, global flags and conflicts.

## 01.05: DI ownership and trait bindings

### Context

Stage 01.05 investigates dI ownership and trait bindings before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.05 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Verify ownership/pointer identity, missing-vs-failing optional services, replacement and immutable registry behavior; record Send/Sync/lifetime limits.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-02 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-02)

### Question

How can the container supply T, Arc<T>, and Arc<dyn Trait> without silently cloning shared services?

### Deliverable

A declaration and resolution fixture with type constraints and binding syntax candidates.

## 01.06: Concurrent DI recovery

### Context

Stage 01.06 investigates concurrent DI recovery before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.06 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Test direct, indirect and cross-task cycles, simultaneous requests, failed/cancelled initialization and a later successful retry; no hangs in bounded tests.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-02 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-02)

### Question

Which synchronization and cycle-detection model avoids deadlock and duplicate singleton success while allowing retry after failure or cancellation?

### Deliverable

Reproducible contention/cancellation traces and a comparison of waiter and recovery strategies.

## 01.07: Sync and async execution

### Context

Stage 01.07 investigates sync and async execution before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.07 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Demonstrate disabled async path, current-thread default and explicit multithread opt-in; distinguish cooperative cancellation from blocking interruption.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-03 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-03)

### Question

Can sync apps remain Tokio-free while rejecting transitive async dependencies and supporting explicit async runtime selection?

### Deliverable

Sync and async example builds with dependency trees, separate runtime traces and an execution recommendation.

## 01.08: Hook ordering and finalization

### Context

Stage 01.08 investigates hook ordering and finalization before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.08 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Exercise normal order, before/handler/after/finally failure, cancellation, cleanup failures and both streams; keep an unaccepted ordering open.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-04 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-04)

### Question

How should hook eligibility, failure and committed output interact without obscuring the primary error?

### Deliverable

Numbered traces and a recommendation for hooks/finalization/observable output ordering.

## 01.09: Output normalization and framing

### Context

Stage 01.09 investigates output normalization and framing before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.09 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Compare text/JSON enabled and disabled, unit/ExitCode, custom results, parse errors, auxiliary messages, broken pipes and partial output.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-05 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-05)

### Question

How can native and custom results coexist while producing distinguishable structured errors and auxiliary stderr diagnostics?

### Deliverable

Runnable output fixtures, stream/exit captures, and alternatives for framing and coherence.

## 01.10: Effective command metadata

### Context

Stage 01.10 investigates effective command metadata before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.10 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Verify overrides, aliases, defaults, cardinality and conflicts; hide injection and secrets; capture introspection without service/runtime startup.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-06 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-06)

### Question

Can one metadata source match parsing, help, completion and schema with no business initialization?

### Deliverable

Compared parser/metadata fixtures, explicit schema versioning and a proposal for unsupported validators/discovery.

## 01.11: Configuration engine comparison

### Context

Stage 01.11 investigates configuration engine comparison before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.11 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Verify precedence, recursive tables, array replacement, isolated environment/dotenv handling; compare latency, binary size, RAM and maintenance.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-07 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-07)

### Question

How do Figment and a lightweight own loader compare on the same layered data, validation, provenance and footprint?

### Deliverable

Two comparable prototype variants, raw measurements and a justified recommendation, not an automatic engine selection.

## 01.12: Portable TOML persistence

### Context

Stage 01.12 investigates portable TOML persistence before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.12 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Show no overwrite for invalid inputs, comment and unknown field preservation, concurrent writers, redaction and platform-specific replacement limits.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-08 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-08)

### Question

How can read-modify-write lock and replace TOML across platforms without losing edits or revealing secrets?

### Deliverable

Failure and concurrency traces, portability findings and a safe persistence recommendation.

## 01.13: Test isolation

### Context

Stage 01.13 investigates test isolation before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.13 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Verify separate singleton identities, independent input/output and temp paths, no global environment mutation and a sync plus async path.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-09 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-09)

### Question

Can in-process test apps exercise actual commands with independent services, environment, filesystem and streams?

### Deliverable

Two concurrent isolated app fixtures, test-only declarative override evidence and harness limitations.

## 01.14: Comparable performance baselines

### Context

Stage 01.14 investigates comparable performance baselines before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.14 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Measure binary size, startup/execution, peak RAM and allocations, threads, build time/disk, dependencies and scaling; no budget without data.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-10 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-10)

### Question

What resource profile do equivalent Rust std, Clap and progressively equipped CLI baselines actually exhibit?

### Deliverable

Reproducible workloads, toolchain and release profiles, multiple samples and before/after raw results.

## 01.15: Platform and feature feasibility

### Context

Stage 01.15 investigates platform and feature feasibility before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.15 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Check tooling/version, dependency tree and portability for OS strings, signals, locks, paths, pipes and exit codes; distinguish observed from planned.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. Stage 01 prerequisites: #2, #4, #6 and #7.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-11 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-11)

### Question

Which declared feature combinations and platform behaviors are actually supported across Linux, Windows and macOS?

### Deliverable

A matrix with commands, failures and known limits before setting an exact MSRV or support statement.

## 01.16: Consolidate POC evidence

### Context

Stage 01.16 investigates consolidate POC evidence before production work. The Stage 00 specifications define the requirements, not the implementation result.

### Goal

Produce reproducible evidence for the 01.16 decision or integration boundary.

### Scope

Build or collect the smallest evidence set needed to answer the question. Compare credible alternatives under equivalent inputs and record unresolved limitations.

### Acceptance criteria

- [ ] Wait for related POCs; record pass/fail and limits, use issue-linked review for changed decisions, do not accept unresolved candidates or turn prototype code into production code.
- [ ] Include evidence artifacts or logs, reproduction commands, observed limits and a recommendation or an explicit unresolved result.
- [ ] Keep production changes and any architectural approval separate.

### Non-goals

Implement a production feature, select untested dependencies or silently change an approved contract.

### Constraints

Use an isolated prototype or fixtures; preserve the approved requirements. Note exact toolchain, commands, cases, outputs and limitations. Keep unverified API candidates proposed, not accepted. This is a consolidation task; blocked by 01.01–01.15 after those issues exist.

### References

- [Stage 01 plan](https://github.com/ailuracollective/coconsole/blob/main/plan/01-research-and-proofs-of-concept.md#substages)
- [POC-11 evidence requirements](https://github.com/ailuracollective/coconsole/blob/main/docs/specifications/open-evidence.md#poc-11)

### Question

Which experimental results support implementation, which gaps remain and which proposed changes need an ADR?

### Deliverable

A traceable evidence index tied to POC issues, impacted requirements and any proposed ADRs.
