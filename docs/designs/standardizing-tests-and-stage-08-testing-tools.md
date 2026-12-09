# Standardizing Coconsole tests and developing Stage 08 testing tools in parallel

* **Author:** Pablo Santiago Guerra
* **Status:** Approved — maintainer decision, 2026-12-09: Q2 resolved below;
  checker mechanics specified in the Technical Plan compliance-check
  subsection. Implementation follows the Detailed Implementation Plan order.
* **Date:** 2026-12-09

--------------------------------------------------------------------------------

## Overview

This design covers two pieces of work that share one written standard but
have different owners, stages, and entry gates.

**Layer A — internal test organization (Stage 00.08 quality standards).** A
repository standard for how tests are laid out, named, and supported inside
each crate, implemented as small per-crate test-support modules. It applies
continuously while Stages 02–07 grow the framework and is audited at
Stage 11. It is not part of Stage 08: Stage 08's objective is consumer-facing
tools, "distinct from internal framework tests"
(`plan/08-testing-infrastructure.md`, Objective).

**Layer B — consumer testing tools (Stage 08).** The `coconsole-testing`
crate (substages 08.01–08.16): an isolated test application, in-process
command invocation, container and singleton isolation, declarative service
overrides, input simulation, output capture, result and JSON assertions,
environment, configuration, and filesystem isolation, async and lifecycle
testing, integration utilities, and documentation. It is dogfooded as a
downstream harness first and frozen as a public API only after its entry
gates pass and at least one external consumer has migrated to it.

The two layers must not be conflated. Layer A exists because internal tests
already duplicated the same support patterns per file. Layer B exists
because external application authors will need the same evaluation surface
the framework uses internally, exposed as a supported public contract. One
compiled artifact cannot serve both under the current crate boundaries
(`docs/architecture/crate-boundaries.md:18-35`): internal crates have closed
dev-dependency lists with no testing edge, the facade may not take a reverse
dev edge to testing, and every internal crate sits inside
`coconsole-testing`'s transitive dependency closure, so a shared internal
dependency on the current testing crate would be cyclic. Layer B is
therefore additive downstream coverage; internal framework tests remain
independent of it and must exist and pass whether or not Stage 08 is
complete. A broken Layer B harness must never be able to hide a product
failure.

## The Problem

The framework's own tests grew without a shared standard. Repository
inspection (2026-12-09) found 194 `#[test]` functions in three coexisting
styles — inline `#[cfg(test)]` modules (8 inline blocks, 3 file-based
`mod tests;`), per-crate integration files under `tests/` (17 top-level
files in `coconsole`, 12 in `coconsole-container`), and fixture suites
(24 macro fixture sources driven by
`crates/coconsole-macros/tests/run-fixtures.py`, plus facade fixtures of
which only `canonical`, `aliased`, and `executable` are Cargo packages).
The same support patterns were copied instead of shared:

- a `TEST_LOCK` mutex redeclared in five container test files;
- 62 static `AtomicUsize` counter declarations across 14 test files, in
  two different sharing scopes (function-local per test in facade tests,
  module-level per binary in container tests) treated as one pattern;
- build/reset helpers reimplemented per file, a `Gate` rendezvous struct
  copied four times, and a `run_bounded` helper copied three times across
  container tests;
- three independent fixture-driver harnesses (Python runner, cargo-check
  driver, cargo-build/process driver) with three failure-reporting styles,
  and macro diagnostic strings duplicated between the Python runner tables
  and production messages;
- facade integration tests importing the hidden surface directly
  (`coconsole::__internal::{execute_root, execute_nested}` in at least
  10 test files) instead of a shared harness or a stated policy.

Each new test file currently takes the path of least resistance: copy the
nearest file's statics, lock, and helpers. No checker, owner, or acceptance
metric stops the next copy. Two further problems block the consumer-facing
half: Stage 08 depends on "relevant 03–07 slices" with no enumerated slice
map, and its entry gate POC 01.13 (evidence item POC-09) requires
environment, stream, temporary-path, and async cases that a naive parallel
plan would defer. Finally, the isolation question — how tests are isolated
from process-global environment, working directory, and streams, and from
shared container singletons — shapes the test-application API and cannot be
deferred until after that API is written.

## Goals

* **Layer A has a written, owned standard.** The standard is recorded under
  Stage 00.08 quality standards with a named artifact location and owner,
  states which pattern is canonical per test category (inline unit test,
  integration test, macro fixture, downstream fixture), and bans raw
  redeclaration of locks, counters, and build/reset/Gate helpers outside
  each crate's support module.
* **Duplication outside support modules reaches zero, measurably.**
  Baseline (2026-12-09, recorded counting procedure): 5 `TEST_LOCK`
  redeclarations, 62 static counter declarations in 14 files, 4 `Gate`
  copies, 3 `run_bounded` copies. Exit evidence for Layer A1: zero
  redeclarations outside support modules in every crate, a mechanical
  compliance check in the repository's script checks that fails on new
  redeclarations, and test parity — 194 tests still present and passing,
  including `#[should_panic]` panic-passthrough cases, which no helper may
  normalize away.
* **Layer A is split by risk.** A1 (layout, naming, counter classification
  by scope, fixture style, assertion style) starts immediately, container
  first, extracting its support module from the existing real duplication
  and codifying the standard from that migration. A2 (lock, reset, and
  other global-state patterns) starts only after the isolation inventory
  decides inject vs serialize vs subprocess per state class, and carries a
  removal criterion tied to the constructor limitations that forced the
  patterns.
* **Layer B starts from decisions, not from a public API.** Before any
  consumer slice: a recorded POC 01.13 finding and promotion decision
  (01.16), a definition of what "validated" evidence means, an enumerated
  per-substage slice map replacing "relevant 03–07 slices", the
  global-state isolation inventory, and a public-execution-surface decision
  (the harness must not assert on the hidden `__internal` ABI).
* **Layer B grows in gated slices.** 08.01/08.02 after 03.17 plus minimal
  05/06 slices; 08.03 after 04.05–04.07; 08.04 only after a written 04.17
  contract and a facade-surface decision; 08.06 split into argv and stdin;
  08.07 split into injected-output capture (early) and process-stream
  capture (deferred, serialized, platform-tested); 08.09 after 06.11/06.13
  with golden fixtures; 08.13/08.14 after their coordinated 04/05 contracts
  under one owner; 08.15 extracted only from a second real duplication;
  08.16 after 08.01–08.08 stabilize. No public freeze without at least one
  external consumer migration; until then the crate stays experimental.
* **Layer B proves it can fail.** Known-bad fixtures must fail, assertions
  must be shown capable of failing, and helpers must not normalize panics,
  exit codes, or streams. Harness coverage is additive: no framework test
  is deleted or moved into Layer B as a replacement for internal coverage.
* **Planning documents stop contradicting the staging.** Stage 08's
  objective and dependency line, the independence sentence in
  `plan/dependencies.md`, the stage-graph caption, and the work-management
  definition of done are reworded so that Layer A (Stage 00.08, continuous)
  and Layer B (Stage 08, gated) are each schedulable without ignoring the
  other document.

## Non-Goals

* No single compiled test-support dependency shared by all internal crates
  under the current boundaries, and no boundary amendment, new crate, or
  feature-gated public support module without a recorded ADR-22 decision.
* No public freeze of `coconsole-testing` before its gates pass and an
  external consumer migrates; no assertion surface over the hidden
  `__internal` path.
* No migration of facade or other framework tests into `coconsole-testing`
  as a substitute for internal coverage; the only legal dogfooding hosts
  are the testing crate's own tests, downstream fixture packages, and
  `coconsole-cli` dev tests.
* No upfront utility layer (08.15) and no user guides (08.16) before real
  duplication and a stable 08.01–08.08 surface exist.
* No process-level stdout/stderr capture, environment mutation, or
  working-directory isolation as an early deliverable; those wait for the
  per-class isolation decision.
* No change to product behavior in Stages 03–07 to make tests easier to
  write, except where a hidden global is itself a product defect recorded
  against the owning stage.

## Open Questions

* **Resolved — Question 1 (Layer A mechanism)**: author decision, two
  support homes per crate (`tests/common/mod.rs` for integration tests,
  `#[cfg(test)]` module for inline tests, no new Cargo edge), enforced by a
  mechanical compliance check. See Technical Plan.
* **Resolved — Question 2 (standard home)**: author decision. The Layer A
  standard is recorded in `docs/quality.md` ("Test organization" section)
  and owned by substage **00.08** without splitting it: Layer A is a
  continuous 00.08 responsibility applied per crate while Stages 02–07
  grow, audited at Stage 11. Scheduling is the Detailed Implementation
  Plan's Unit 0–5 sequence, not a new substage ID. See Technical Plan.
* **Resolved — Question 3 (`__internal` policy)**: author decision,
  sanctioned internal entry confined to the facade's support module; no
  test file imports `__internal` directly. See Technical Plan.
* **Question 4 (entry evidence)**: what counts as "validated" for
  POC 01.13, and does POC-09's scope (environment, streams, temp paths,
  async) or the staged deferral list govern Layer B's first slices?
* **Question 5 (isolation)**: per state class (environment, working
  directory, stdout/stderr, signals, static singletons, test-support
  statics), inject, serialize, or subprocess — and under which test-runner
  assumption (sequential `cargo test` binaries vs parallel-binary runners)?
* **Question 6 (dogfooding host)**: which named downstream fixture package
  first exercises Layer B against the facade/public surface, given
  `coconsole-cli` arrives at Stage 10?
* **Question 7 (freeze rule)**: what observable criteria define "frozen"
  for `coconsole-testing` — semver commitment, API review, compiled-guide
  examples, feature matrix — beyond the external-consumer requirement?

## Technical Plan (Architecture)

Two layers, one documented standard, no new Cargo edges. The standard is
normative text; the implementations are per-crate and downstream. Nothing in
Layer A depends on Layer B, and nothing in Layer B may depend on internal
framework tests.

```mermaid
flowchart TD
  STD["Test-organization standard<br/>docs/quality.md, Stage 00.08"] --> CHK["Compliance check<br/>scripts/check_test_organization.py"]
  STD --> SUP["Per-crate support homes<br/>tests/common/mod.rs + cfg(test) module"]
  SUP --> INT["Internal tests<br/>core, container, config, macros annex,<br/>facade, tools"]
  CHK --> CI["Repository quality commands"]
  INT --> PROD["Framework crates<br/>(no testing edge)"]
  INV["Global-state isolation inventory<br/>decision record"] --> A2["Layer A2 patterns:<br/>lock, reset, per-class mechanisms"]
  INV --> B["Layer B: coconsole-testing harness<br/>Stage 08, experimental tier"]
  PUB["Public facade surface only"] --> B
  B --> DOWN["Downstream fixture packages<br/>driven by testing-crate tests"]
  B -.dev only, Stage 10.-> CLI["coconsole-cli tests"]
```

### Layer A — standard and per-crate support (Stage 00.08)

**Normative artifact.** A "Test organization" section in `docs/quality.md`
(the existing quality-checks document, referenced from `AGENTS.md`), owned
by substage 00.08. It states, per test category, the canonical style and
the banned patterns:

| Category | Canonical form | Banned outside support modules |
| --- | --- | --- |
| Inline unit tests (`#[cfg(test)]` in `src/`) | `#[cfg(test)] mod tests;` support submodule for shared helpers | raw static counters/locks in test bodies |
| Integration tests (`tests/*.rs`) | `tests/common/mod.rs` included per binary, helpers needed by that binary only | redeclared `TEST_LOCK`, static counters, build/reset, `Gate`, `run_bounded` copies |
| Macro fixtures (`coconsole-macros/tests/fixtures/`) | unchanged Python driver; diagnostic strings generated or asserted from production constants where feasible | duplicated diagnostic string tables |
| Downstream/fixture packages (facade `tests/fixtures/`) | driven packages stay; `#[path]` module fixtures stay modules | new ad-hoc driver styles without a checker rule |

Counter classification is normative before any helper is written: per-test
counters are function-local statics (no lock); per-binary counters and
locks live once in the support module. A per-binary lock serializes only
within its test binary; the standard states the sequential
`cargo test` binary assumption explicitly, and any test touching
process-global state (environment, working directory, streams) follows the
Layer A2 mechanism decided by the inventory, not a local lock.

**Two homes, one per compilation context.** Integration tests cannot see
`#[cfg(test)]` items in `src/`, and inline tests cannot import
`tests/common`. Each crate therefore carries both homes when it has both
test kinds: `crates/<crate>/tests/common/mod.rs` (plus `mod common;` in
files that use it) and a `#[cfg(test)] support` module in `src/` (or inside
the existing `mod tests`). No Cargo edge is added; crates with closed
dev-dependency lists (`coconsole-core`, `coconsole-macros`) gain no edge.
Macros is governed by an annex: its fixture driver and fixture sources keep
their form, and the standard binds only naming, driver output, and the
diagnostic-string rule above.

**`__internal` policy (author decision).** The hidden facade path is a
sanctioned internal entry confined to the facade's support modules: only
`crates/coconsole/tests/common/mod.rs` (and its `#[cfg(test)]` counterpart)
may import `coconsole::__internal`; test files receive narrowed helpers
(execute root/nested, outcome classification) from support. The compliance
check fails on any other direct import. This preserves current coverage of
the version argument and nested executor signature without creating a
public execution API.

**Compliance check.** `scripts/check_test_organization.py`, following the
`scripts/check_architecture.py` precedent, run with the existing Python
checks. Specified mechanics (author decision, 2026-12-09):

* **Rules (stable IDs).** `TO-LCK-01`: at most one `TEST_LOCK`
  declaration per crate, only in a support home. `TO-CNT-01`: no
  module-level static counter declarations outside support homes;
  function-local per-test counters inside test functions are allowed.
  `TO-HLP-01`: no `Gate`/`run_bounded`/build/reset helper definitions
  outside support homes. `TO-INT-01`: no `coconsole::__internal` import
  outside the facade support homes. `TO-DUP-01`: the same helper defined
  in both support homes of one crate with an identical
  whitespace-normalized body (closes the cross-home evasion).
* **Scanned universe.** `crates/*/tests/**/*.rs` and `#[cfg(test)]`
  modules in `crates/*/src/**/*.rs`, stdlib-only line/brace scanning
  (no AST dependency). Excluded permanently, never via allowlist:
  `crates/*/tests/fixtures/**` downstream packages, which deliberately
  exercise the hidden `__internal` ABI; also `experiments/**` and
  `target/`. Function-local vs module-level counters are distinguished
  by brace depth relative to the enclosing `fn` item.
* **Support homes (path set).** Per crate: `crates/<crate>/tests/common/**`
  and `crates/<crate>/src/test_support.rs` (or a `test_support.rs` under
  `src/**/tests/`); declarations inside the existing inline `mod tests`
  support submodule count only when that file is the crate's declared
  inline home.
* **Allowlist.** `scripts/test_organization_allowlist.txt`: one entry per
  line, fields separated by single spaces (repository paths contain no
  spaces): `RULE path expires_at_substage reason...`. `#` starts a
  comment; blank lines ignored. The checker requires
  `--current-substage XX.YY` (CI passes it explicitly); an entry is
  expired when the current substage is numerically greater than
  `expires_at_substage`. Expired entries and unallowlisted violations
  fail the check.
* **Counts vs exit code.** The checker always prints raw per-rule counts
  and the allowlisted subset; it exits 0 only when there are zero
  unallowlisted violations and zero expired entries. Layer A completion
  still requires raw counts of zero (empty allowlist), per the
  Verification Plan.
* **Output.** One line per violation, `RULE path:line: message`, sorted
  by path, line, then rule, followed by a per-rule summary
  (`raw=<n> allowlisted=<n>`). Deterministic output is required so the
  baseline counts are reproducible.
* **Seeding.** Unit 1 ships the checker together with an allowlist
  listing every current violation (generated by the checker, reviewed
  in the same change); the CI step (Unit 0 item 3) lands only with
  Unit 1, never before it.

**Migration order.** Container first (5 lock redeclarations, 4 `Gate`
copies, 3 `run_bounded` copies across its 12 integration files): extract
one support module, move the patterns, delete the copies, then codify the
standard text from that migration. Then facade (17 integration files:
counter classification, `__internal` confinement, `find_in_chain` and
`registry()`/`resolve_in()` helpers, `BuildError` boilerplate), then core
(inline/file-based test modules), then tools. Each migration keeps test
parity: the same test names and assertions, including panic-passthrough
cases, with before/after counts recorded by the checker's counting rules.

### Layer A2 gate — isolation inventory (decision record, no code)

Before locks, reset, or any global-state pattern is standardized, an
inventory records every process-global and shared-state class: environment,
working directory, stdout/stderr, signals, static singletons in production
code, and test-support statics (counters, locks, temp paths). Per class it
records one strategy — inject an existing abstraction (06.01–06.03 injected
streams, 07.08 environment service), serialize (single lock, stated runner
assumption), or subprocess (true process isolation) — plus the observable
evidence that the strategy holds (for example constructor counts proving
no shared singleton). A2 helpers carry a removal criterion: when the
Stage 04 constructor seam that forced statics-plus-lock is superseded by
Layer B container isolation (08.03/08.05), the transitional helpers are
deleted, not kept.

### Layer B — `coconsole-testing` harness (Stage 08)

**Dependency direction.** `coconsole-testing` depends only on `coconsole`
and `coconsole-core` (existing allowlist). It never asserts on
`__internal`: its execution surface is the public facade API, whose shape
is an entry-gate decision (Open Question 4/7). It is published as
experimental until the freeze rule is met. Framework crates never depend on
it, in any target; framework tests are additive protection, not harness
dogfood.

**Dogfooding hosts (legal consumers).** (1) The testing crate's own
integration tests. (2) Downstream fixture packages it drives by cargo —
the existing `hidden_contract_fixtures` pattern — evaluating the facade as
an external consumer would. (3) `coconsole-cli` dev tests at Stage 10.
Facade tests in `crates/coconsole/tests/` are not a host and are not moved.

**Entry gates before the first consumer slice** (each with recorded
evidence, not a plan-row reference): POC 01.13 finding recorded and
promotion decided at 01.16, with POC-09 scope reconciled against the
deferral list; "validated" defined as named evidence (recorded decision or
passing conformance tests); the per-substage slice map replacing "relevant
03–07 slices"; the isolation inventory above; the public-execution-surface
decision. Negative controls are part of the first slice, not a later
hardening step: fixtures that must fail (wrong exit code, wrong stream
separation, leaked singleton, mutated environment), each asserted to fail
for the stated reason.

**Sliced growth** follows the staging in Goals: builder/invocation first
(08.01/08.02 after 03.17 + minimal 05/06), DI-coupled pieces after their
04 contracts (08.03/08.05), 08.04 only after the written 04.17 contract and
facade-surface decision, output split (08.07 injected vs process), JSON
after 06.11/06.13 behind the `json` feature with golden fixtures generated
from recorded protocol inputs, async/lifecycle (08.13/08.14) after the
coordinated 04/05 contracts under one owner, feature matrix mirroring
optional JSON/config/async with no mandatory Tokio.

### Planning-document changes the architecture requires

Stage 08's objective gains the sentence excluding internal test
organization; its dependency line is replaced by the slice map reference
and the statement that framework tests must pass regardless of Stage 08 and
must not depend on its tools; `plan/dependencies.md` states arrows are
stage-level only and Stage 08's edges gate Layer B only; the
work-management definition of done gains the test-organization row. Exact
rewordings are enumerated in the Detailed Implementation Plan step.

## Alternatives Considered

The selected approaches are described in the Technical Plan: Layer A as a
Stage 00.08 standard with per-crate support modules, Layer B as gated
Stage 08 slices of `coconsole-testing`. The alternatives below were weighed
during brainstorming (round 1 and round 2) or at the architecture gates of
this draft.

### Alternative A: Start Stage 08 early with substages 08.01–08.06, defer the rest

* **Pros**: Visible progress on consumer tooling while Stages 03–07 are
  still moving; minimal app execution is explicitly permitted by
  `plan/dependencies.md:34`.
* **Cons**: The early set is the most contract-coupled set. 08.04 needs the
  one-line 04.17 override contract; 08.05 needs unsettled 04.13–04.16
  singleton/concurrency semantics; 08.02 needs 03.17, which itself needs
  minimal 05/06 slices; 08.06 mixes argv and stdin surfaces. It also frames
  internal test support as public Stage 08 work.
* **Reason for Rejection**: Both review rounds found the slice ordering
  inverts the dependencies; proceeding converts every Stage 04–06 contract
  change into rework in a second public API.

### Alternative B: Full waterfall — all of Stage 08 after Stages 05–07 complete

* **Pros**: Zero harness rework against moving contracts; single API design
  pass at the end.
* **Cons**: `plan/dependencies.md:34` permits starting earlier; the
  isolation inventory and slice map must exist early to shape 08.01
  correctly; consumer feedback arrives only at the release stages.
* **Reason for Rejection**: Decision work is needed before 08.01 regardless,
  and gated slices (08.01/08.02 after 03.17 + minimal 05/06) capture value
  without freezing a public API.

### Alternative C: One shared `coconsole-testing` dependency for all internal tests

* **Pros**: One compiled home for counters, locks, Gate, and helpers; no
  per-crate copies.
* **Cons**: `coconsole-testing` normal-depends on the facade, which depends
  on core/container/config/macros, so every internal dev edge back to
  testing is cyclic against the documented topological order including dev
  edges (`docs/architecture/crate-boundaries.md:32-33`). The facade and
  macros are explicitly barred from a reverse dev edge (line 31), and
  core/container/config/macros have closed dev-dependency lists with no
  testing edge.
* **Reason for Rejection**: Cyclic under the current boundary baseline; a
  broken shared harness would also sit in every crate's test build,
  reintroducing the masking risk the design forbids.

### Alternative D: New zero-dependency leaf support crate

* **Pros**: The only acyclic shared-dependency variant (a leaf consumed in
  dev by every crate), carrying exactly the duplicated dependency-free
  patterns (lock, counters, Gate, bounded runner).
* **Cons**: An ADR-22 allowlist amendment plus a permanent
  zero-dependency constraint on the leaf, a publish/semver decision, and
  one shared failure domain for test builds, to remove tens of duplicated
  lines per crate.
* **Reason for Rejection**: Rejected by author at the mechanism gate in
  favor of two support homes per crate plus a mechanical checker; revisit
  only if per-crate copies demonstrably drift past the checker.

### Alternative E: Support modules generated from one template, drift-checked in CI

* **Pros**: One authoritative source without a compiled dependency; the
  suite is one because its source is one.
* **Cons**: Codegen tooling to maintain; container (registry/reset) and
  facade (execution) needs differ semantically, so the template either
  grows conditional branches — the same coupling in disguise — or per-crate
  extension blocks that drift again; every template change regenerates
  every crate at once.
* **Reason for Rejection**: Rejected by author at the mechanism gate in
  favor of two support homes per crate; the checker provides drift
  detection without a generator.

### Alternative F: Migrate facade tests to a new public execution surface

* **Pros**: Internal tests would exercise only supported API, the same
  surface Layer B later wraps.
* **Cons**: New public product API is Stage 05 work, needed before its time
  to satisfy a test-organization goal; the public surface may not express
  current cases (version argument, nested executor signature) without
  losing internal-contract coverage.
* **Reason for Rejection**: Rejected by author at the `__internal` policy
  gate in favor of the sanctioned, support-confined internal entry. The
  separate Layer B decision — what public surface the harness may assert
  on — remains an entry gate.

### Alternative G: Contract-first harness on every injectable seam up front

* **Pros**: Harness contract stable from the first slice; fakes let 03–07
  be tested before their contracts land; drift detected by conformance
  suite.
* **Cons**: Every seam invented before evidence exists is a premature
  abstraction and a second surface to freeze; a fake encoding a wrong
  assumption produces false confidence; two implementations to maintain.
* **Reason for Rejection**: Adopted only in reduced form — seams with
  existing evidence (injected streams 06.02–06.03, environment service
  07.08), stable/experimental tier marking, conformance against real
  slices as they land.

### Alternative H: Black-box subprocess harness first

* **Pros**: Environment, config, filesystem, and stream isolation without
  DI or runtime internals; no in-process global-state hazards.
* **Cons**: Contradicts 08.02's in-process mandate as the primary mode;
  slower tests and build orchestration; cannot observe async, hooks, or
  cancellation.
* **Reason for Rejection**: Not adopted as a precursor. Subprocess
  isolation remains the per-class fallback where the isolation inventory
  decides inject/serialize cannot hold.

## Detailed Implementation Plan

One ordered list. Later work units start only when their gate evidence is
recorded; a work unit that lists a gate file does not begin before that file
exists. No production behavior changes in Layer A work units except the
named diagnostic-constant extraction in unit 6.

### Unit 0 — Governance and planning records (no code)

1. `docs/quality.md` (Modify) — add the normative "Test organization"
   section: categories, canonical forms, banned patterns, counter
   classification, runner assumption, counting procedure, and the recorded
   2026-12-09 baseline (194 tests; 5 `TEST_LOCK` redeclarations; 62 static
   counter declarations in 14 files; 4 `Gate` copies; 3 `run_bounded`
   copies; 24 macro fixtures in 25 invocations).
2. `AGENTS.md` (Modify) — add `python scripts/check_test_organization.py`
   to the verification command list so the check is discoverable.
3. `.github/workflows/rust-ci.yml` (Modify) — run the new checker in the
   existing "Architecture guard and fixtures" step, beside
   `check_architecture.py`. Lands only together with Unit 1 (checker,
   seeded allowlist, checker tests in one change).
4. `plan/00-project-foundation.md` (Modify) — substage 00.08 deliverable
   gains the test-organization standard artifact and Layer A ownership.
5. `plan/08-testing-infrastructure.md` (Modify) — objective gains the
   sentence excluding internal test organization; dependency line replaced
   by the slice-map reference, experimental marking, and the independence
   sentence; completion gate rewritten as measurable clauses per substage,
   with dogfooding as non-blocking evidence and the freeze rule stated.
6. `plan/dependencies.md` (Modify) — arrows declared stage-level only with
   Stage 08 edges gating Layer B; `S01 --> S08` edge added for 01.13;
   minimal-execution slice IDs named once the slice map exists; framework
   test independence clarified ("must exist and pass regardless; only
   `coconsole-cli` tests and downstream fixtures may consume
   `coconsole-testing`"); Stage 05's Stage 03 prerequisites enumerated with
   03.17 explicitly excluded.
7. `plan/README.md` (Modify) — continuous-responsibilities sentence gains
   the test-organization standard (applied per crate, audited at Stage 11);
   planning rules tie independent slices to recorded prerequisites.
8. `plan/work-management.md` (Modify) — definition-of-done Testing row
   gains: tests use the per-crate support module; no new lock, counter, or
   build/reset helper is redeclared in a test file.
9. `docs/specifications/open-evidence.md` (Modify) — POC-09 entry updated
   when 01.13 executes: finding, scope reconciliation against the deferral
   list, and promotion decision reference (01.16). No status claim before
   the POC runs.

### Unit 1 — Compliance checker

10. `scripts/check_test_organization.py` (Create) — stdlib-only checker
    implementing the Technical Plan rules (one lock per crate in a support
    home; no static counters or duplicated Gate/run_bounded/build/reset
    helpers outside support homes; no facade `__internal` import outside
    facade support homes), emitting the baseline counts.
11. `scripts/test_organization_allowlist.txt` (Create) — migration
    exceptions in the specified format (`RULE path expires_at_substage
    reason...`, `#` comments), seeded with every current violation.
    Expired entries fail the check.
12. `scripts/test_check_test_organization.py` (Create) — unit tests over
    synthetic fixture trees for each rule and the allowlist expiry logic,
    following `scripts/test_architecture.py`.

### Unit 2 — Container migration first (worst duplication)

13. `crates/coconsole-container/tests/common/mod.rs` (Create) — single
    `TEST_LOCK` with stated poison policy, per-binary counter holder,
    build/reset helpers, `Gate`, `run_bounded`/`SCENARIO_BOUND`.
14. `crates/coconsole-container/tests/concurrent_initialization.rs`,
    `crates/coconsole-container/tests/dependency_cycles.rs`,
    `crates/coconsole-container/tests/dependency_graph.rs`,
    `crates/coconsole-container/tests/erased_resolution.rs`,
    `crates/coconsole-container/tests/lazy_initialization.rs`,
    `crates/coconsole-container/tests/optional_resolution.rs`,
    `crates/coconsole-container/tests/service_descriptors.rs`,
    `crates/coconsole-container/tests/service_registry.rs`,
    `crates/coconsole-container/tests/singleton_cancellation.rs`,
    `crates/coconsole-container/tests/singleton_failure_retry.rs`,
    `crates/coconsole-container/tests/singleton_resolution.rs`,
    `crates/coconsole-container/tests/transient_resolution.rs`
    (Modify, all 12) — delete local copies, import `common`, keep test
    names and assertions identical.
15. `crates/coconsole-container/src/test_support.rs` (Create) — shared
    helpers for the file-based inline modules; declared from
    `crates/coconsole-container/src/lib.rs` (Modify) under
    `#[cfg(test)]`.
16. `crates/coconsole-container/src/registry/tests.rs` and
    `crates/coconsole-container/src/wait_edges/tests.rs` (Modify) — consume
    `test_support` instead of local helper copies.

### Unit 3 — Facade migration (`__internal` confinement)

17. `crates/coconsole/tests/common/mod.rs` (Create) — the only integration
    home allowed to import `coconsole::__internal`: narrowed execute
    root/nested helpers, outcome classification, `find_in_chain`,
    `registry()`/`resolve_in()` helpers, per-binary counter holder with
    its lock policy stated.
18. `crates/coconsole/tests/builtin_options.rs`,
    `crates/coconsole/tests/clap_adapter.rs`,
    `crates/coconsole/tests/command_hierarchy.rs`,
    `crates/coconsole/tests/command_names.rs`,
    `crates/coconsole/tests/command_naming.rs`,
    `crates/coconsole/tests/declared_globals.rs`,
    `crates/coconsole/tests/executable_facade.rs`,
    `crates/coconsole/tests/explicit_registration.rs`,
    `crates/coconsole/tests/flag_rules.rs`,
    `crates/coconsole/tests/global_options.rs`,
    `crates/coconsole/tests/handler_injection.rs`,
    `crates/coconsole/tests/hidden_contract_fixtures.rs`,
    `crates/coconsole/tests/service_composition.rs`,
    `crates/coconsole/tests/standalone_root.rs`,
    `crates/coconsole/tests/sync_execution.rs`,
    `crates/coconsole/tests/text_output.rs`,
    `crates/coconsole/tests/trait_bindings.rs` (Modify, all 17 top-level
    integration files) — remove direct `__internal` imports and copied
    helpers; consume `common`; function-local per-test counters stay in
    place (classified, not moved).
19. `crates/coconsole/src/test_support.rs` (Create) and
    `crates/coconsole/src/lib.rs` (Modify, `#[cfg(test)]` declaration) —
    inline-home counterpart for `src/application.rs` and
    `src/commands.rs` (Modify both to consume it).

### Unit 4 — Core migration

20. `crates/coconsole-core/src/test_support.rs` (Create) and
    `crates/coconsole-core/src/lib.rs` (Modify, declaration) — inline home
    for core's 8 `#[cfg(test)]` sites.
21. `crates/coconsole-core/src/capability.rs`,
    `crates/coconsole-core/src/command.rs`,
    `crates/coconsole-core/src/error.rs`,
    `crates/coconsole-core/src/lifecycle.rs`,
    `crates/coconsole-core/src/outcome.rs`,
    `crates/coconsole-core/src/metadata.rs`,
    `crates/coconsole-core/src/metadata/tests.rs` (Modify, 7 files plus
    the `lib.rs` inline module in item 20) — consume `test_support`; no
    Cargo edge is added (core dev-dependencies remain none).

### Unit 5 — Remaining crates under the standard

22. `crates/coconsole-config/` (no file created now) — config has no tests
    today; its first test file must be born with `tests/common/mod.rs`.
    Recorded here so the absence is a decision, not an omission.
23. `crates/tools/tests/common/mod.rs` (Create) and
    `crates/tools/tests/commitlint_hook.rs`,
    `crates/tools/tests/staged_rustfmt.rs` (Modify) — same two-home rule at
    tools scale.
24. `crates/coconsole-macros/tests/run-fixtures.py` (Modify) — expected
    diagnostics move from inline string tables to per-fixture expectation
    files; failure reporting converges on the standard format.
25. `crates/coconsole-macros/tests/fixtures/<name>.stderr` (Create, one per
    fixture source, 24 files matching the existing fixture basenames) —
    generated expectations whose provenance is the recorded macro output at
    migration time, reviewed as the new single source.
26. `crates/coconsole-macros/src/signature.rs`,
    `crates/coconsole-macros/src/inputs.rs`,
    `crates/coconsole-macros/src/service.rs`,
    `crates/coconsole-macros/src/type_check.rs` (Modify) — diagnostic
    strings routed through named constants so expectation files and
    production messages share one definition site; no message text changes.

### Unit 6 — Isolation inventory, then Layer A2 patterns (gated)

27. `docs/decisions/ADR-28.md` (Create) and `docs/decisions/README.md`
    (Modify, register ADR-28) — the inventory: every global-state class
    (environment, working directory, stdout/stderr, signals, production
    static singletons, test-support statics), its strategy
    (inject/serialize/subprocess), the runner assumption, and the
    observable evidence per class. A2 work does not start before ADR-28 is
    Accepted.
28. `crates/coconsole-container/tests/common/mod.rs`,
    `crates/coconsole-container/src/test_support.rs`,
    `crates/coconsole/tests/common/mod.rs`,
    `crates/coconsole/src/test_support.rs`,
    `crates/coconsole-core/src/test_support.rs` (Modify) — implement only
    the A2 patterns ADR-28 approves (lock scope, reset semantics, temp
    roots), each with its removal criterion recorded beside it.
29. Per-file edits from the inventory's evidence column (file list is an
    ADR-28 appendix produced by the inventory task, before any A2 edit) —
    tests touching process-global state move to the decided mechanism.

### Unit 7 — Layer B, `coconsole-testing` (Stage 08, gate by gate)

Gate for the unit: POC 01.13 finding + promotion decision recorded (item
9), slice map recorded (item 6), ADR-28 Accepted (item 27), and the
public-execution-surface decision recorded in `docs/decisions/README.md`
index as a new ADR or an amendment reference from ADR-28's consequences.

30. `crates/coconsole-testing/Cargo.toml` (Modify) — add `coconsole` and
    `coconsole-core` dependencies and the feature matrix mirroring optional
    JSON/config/async; experimental marking in the crate docs. Dependency
    additions beyond the allowlist require their own review record.
31. `crates/coconsole-testing/src/lib.rs` (Modify) — module declarations,
    experimental-tier documentation, no `__internal` re-export.
32. `crates/coconsole-testing/src/app.rs` (Create, 08.01) and
    `crates/coconsole-testing/src/invoke.rs` (Create, 08.02) with
    `crates/coconsole-testing/tests/invocation.rs` (Create) — test-app
    builder and in-process invocation over the public facade surface.
33. `crates/coconsole-testing/src/filesystem.rs` (Create, 08.12 utility
    slice; may precede the Unit 7 gate after dependency review) with
    `crates/coconsole-testing/tests/filesystem_isolation.rs` (Create).
34. `crates/coconsole-testing/src/container_isolation.rs` (Create,
    08.03/08.05) with `crates/coconsole-testing/tests/container_isolation.rs`
    and `crates/coconsole-testing/tests/singleton_isolation.rs` (Create) —
    gated on 04.05–04.07 and 04.13–04.16 semantics.
35. `crates/coconsole-testing/src/overrides.rs` (Create, 08.04) — only
    after the written 04.17 contract exists (`plan/04-dependency-injection.md`
    Modify to state it) and the facade surface it needs is public
    (`crates/coconsole/src/lib.rs` Modify then, as its own reviewed change).
36. `crates/coconsole-testing/src/input.rs` (Create, 08.06) — argv and
    stdin halves as separate submodules; `tests/input_simulation.rs`
    (Create).
37. `crates/coconsole-testing/src/output_capture.rs` (Create, 08.07
    injected half) and `crates/coconsole-testing/src/process_capture.rs`
    (Create, deferred serialized/platform-tested half);
    `tests/output_capture.rs` (Create).
38. `crates/coconsole-testing/src/assertions.rs` (Create, 08.08);
    `tests/result_assertions.rs` (Create).
39. `crates/coconsole-testing/src/json_assertions.rs` (Create, 08.09,
    `json` feature) and golden expectation files under
    `crates/coconsole-testing/tests/fixtures/json/` (Create, generated from
    recorded 06.11–06.13 protocol inputs).
40. `crates/coconsole-testing/src/environment.rs` (Create, 08.10) and
    `crates/coconsole-testing/src/config_fixtures.rs` (Create, 08.11) —
    gated on 07.08 and 07.01–07.05/07.14/07.16 respectively, with
    observation mechanisms from ADR-28.
41. `crates/coconsole-testing/src/async_testing.rs` (Create, 08.13,
    feature-gated, no mandatory Tokio) and
    `crates/coconsole-testing/src/lifecycle_testing.rs` (Create, 08.14) —
    gated on coordinated 04.12–04.16 and 05.03–05.19 contracts under one
    named owner recorded in the slice map.
42. `crates/coconsole-testing/src/utilities.rs` (Create, 08.15) — only
    utilities extracted from a second real duplication, each naming its
    two call sites in its module docs.
43. `crates/coconsole-testing/tests/negative_controls.rs` (Create) and
    `crates/coconsole-testing/tests/fixtures/negative/` (Create) — known-bad
    fixtures that must fail for the stated reason; part of the first Layer B
    slice, not a later hardening step.
44. `crates/coconsole-testing/tests/downstream_fixtures.rs` (Create) and
    `crates/coconsole-testing/tests/fixtures/consumer-smoke/Cargo.toml` +
    `crates/coconsole-testing/tests/fixtures/consumer-smoke/src/lib.rs`
    (Create) — the named downstream dogfooding host, driven by cargo from
    the testing crate's own tests.
45. `crates/coconsole-testing/tests/common/mod.rs` (Create) — Layer B's own
    tests obey Layer A like every crate.
46. `docs/testing-guide.md` (Create, 08.16) and
    `crates/coconsole-testing/examples/` (Create, compiled examples) — only
    after 08.01–08.08 stabilize; examples must compile under the workspace
    checks.

### Verification Plan

* **Checker counts (Layer A exit)**: `python scripts/check_test_organization.py
  --current-substage XX.YY` exits 0 (zero unallowlisted violations, zero
  expired entries); at Layer A completion its printed raw counts show
  zero lock/counter/Gate/run_bounded redeclarations outside support
  homes and the allowlist is empty.
* **Test parity**: workspace test count does not drop below the recorded
  baseline methodology (194 `#[test]` functions at drafting time, recount
  at migration start); `cargo test --workspace --locked` passes, including
  panic-passthrough cases.
* **Compilation/Build**: `cargo check --workspace --locked` and
  `cargo check -p coconsole --no-default-features --locked`.
* **Static Analysis & Linting**: `cargo fmt --all -- --check`;
  `cargo clippy --workspace --all-targets --locked -- -D warnings`;
  `python -m unittest discover -s scripts -p "test_*.py"`;
  `python scripts/check_architecture.py`; `git diff --check`.
* **Layer B gates**: each substage's named 03–07 slice evidence is linked
  from `plan/08-testing-infrastructure.md` before its files land; negative
  controls fail as designed (`cargo test -p coconsole-testing` green
  overall, with the negative fixtures asserted to fail inside the test that
  drives them).
* **Rollback**: Layer A migrations are per-crate and reversible file by
  file; Layer B modules land behind the experimental marking, so removing a
  slice removes only its module and tests, never framework coverage.
