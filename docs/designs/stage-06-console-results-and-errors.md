# Stage 06 Issue Drafting — Design Draft

- **Author:** Pablo Santiago Guerra
- **Date:** 2026-12-10
- **Predecessor:** `concepts_brief.md` (seven-lens brainstorm, refined with
  53 recorded subdecisions)

## Overview & Problem Statement

Stage 06 (Console, Results & Errors) plans 18 substages, 06.01-06.18, that
must become GitHub parent issues under the organization issue contract.
The brainstorm found that the planning documents cannot be turned into
faithful implementation issues as they stand: 14 decisions gate issue
creation without owners, two POCs form dependency cycles, 06.14 belongs to
two slices, the mandatory consolidation issue is missing, and the machine
mode contract is used before it is defined.

The refinement session closed those points interactively. Every resulting
decision is recorded in `concepts_brief.md` under "Key Decisions & Staging
for Next Steps" (items 1-53). This draft turns those decisions into three
reviewable artifacts, in dependency order:

1. An amendment draft for `plan/06-console-results-and-errors.md` that
   records the decisions in the plan itself (slices, 06.19, dependency
   status table, normative mapping, and the corrected statements).
2. A list of ADR/SPEC decision packages in dependency order, which are the
   evidence inputs the issue drafts cite instead of inventing contracts.
3. The issue drafts themselves: one parent per substage 06.01-06.19 plus
   the decided subissues, in English, following the org contract
   (Context, Goal, Scope, Acceptance criteria, plus type-specific sections
   for `fix` and `spike`), carrying `status:needs-review` at creation time
   and never self-promoted to `status:ready`.

Goals: issues that a reader can execute without a separate conversation;
one precise owner per contract; observable acceptance criteria; open
decisions represented as named packages or blockers, never as silent
choices.

Non-goals: implementing Stage 06 code; deciding ADR-15 framing/schema,
the 06.05 routing table, or other package-deferred content inside the
drafts; creating GitHub issues before the human approves the draft file;
amending specifications or ADRs as a side effect of drafting issues.

The next section presents the plan amendment draft. No plan file is
modified until that section is approved, and no GitHub issue is created
until the issue-draft section is approved.

## Technical Plan

Decision references below (D1, D2, ...) are the numbered items in
`concepts_brief.md`, "Key Decisions & Staging for Next Steps".

### Part 1 — Amendment draft for `plan/06-console-results-and-errors.md`

This draft is proposed text, section by section. It is not applied until
this section is approved; applying it is then a preparatory step before
the issue drafts are written.

**Dependencies and constraints.** Replace the prose lists with a status
table: done (01.09, 02.05, 02.07, 05.19, with real issue links), open
(POC-04 ordering evidence into SPEC-15 per D3; ADR-15 framing/schema per
D4), coordination (03.17 as a consumer naming the exact minimal Stage 06
slices it needs, to be named from the Stage 03 text while applying the
amendment; 07.21 via D23). Blocked-by edges exist only for open items
(D47). Remove "06.18 blocked on POC-04" as a self-dependency.

**Naming constraint.** Rewrite around D9/D52: the attribute is renamed
from `#[console]` to `#[cli]` as a breaking public change with migration;
the facade type keeps the name `Console` per SPEC-16. The decision scope
is before 06.01-06.04, not only 06.04. Delete "document" as an option.

**Substages table.** Apply these row changes:

- 06.01: named consumer is the minimal `Console` stdin read API (D29).
- 06.04: prompt-provider reservation removed; deferred to Stage 12 (D32).
  Deliverable is the facade plus the read API consumer from 06.01.
- 06.05: owns message termination and routing; produces the routing table
  (level x mode x result) as its recorded decision deliverable (D10, D11).
- 06.08: owns native-return termination only (D10), via SPEC-17 amendment
  (D46); `E` bound is `CommandError` only (D27); rejection is compile-time
  plus runtime guard (D28); typed preservation includes the Stage 05
  signature inventory shared with 06.02 (D38).
- 06.09: trait owned by the facade (D19); JSON capability is an associated
  constant (D53); the intermediate `CommandResult` alias is removed (D48).
- 06.11: activation is the mixed global + per-call + per-command-disable
  API designed first (D12, D13); `json` is opt-in only (D18); `()` and
  `ExitCode` emit no machine payload (D14); native `String` is verbatim
  (D15); text-only custom output is rejected before the handler (D16);
  help/version stay display text on stdout (D17).
- 06.12: schema and framing decided in ADR-15 for 06.12-06.14 (D4);
  version is a semver string field (D20); the facade owns the document
  type and mapping (D21).
- 06.13: machine-mode diagnostics and secondary failures fold into the
  error document (D5).
- 06.14: Slice D only (D7); per-platform range validated at construction
  (D24); native `ExitCode` reduces to binary success/failure (D25);
  signal reserves: Unix 128+n, Windows only 141 (D26).
- 06.15: caller-supplied interactivity wins (D30); stdin reads may block
  and only the harness times out in tests (D31); active machine mode makes
  `Console` reads return the classified unavailable outcome (D44).
- 06.16: typed values only (D22); boundary in the 06.02 pipeline, facade
  owned, 07.21 consumes it (D23); a typed secret reaching output fails
  the invocation (D51).
- 06.17: stdout broken pipe maps to 141, other write/render failures to
  failure (D36); distinct diagnostics per class, no retry on stderr
  failure, primary status stands (D37).
- 06.18: ordering-evidence spike plus SPEC-15 amendment first, sole
  owner Stage 06, then implementation (D3).
- New row 06.19: consolidation/audit blocked by 06.01-06.18, including
  compiled-examples verification and the pipeline performance baseline
  (D8, D42).

**Native return line termination.** Scope the section to 06.08 native
returns on the text path. Remove "This decision is the newline policy for
06.05"; cross-reference 06.05 message policy instead (D10).

**Crate ownership.** Records: `CommandOutput` trait, error document,
and redaction mechanism in the facade (D19, D21, D23); derive in
`coconsole-macros` referencing facade paths; `__internal` owned jointly
by macros and facade with inventory-first migration (D38); `Console`
injectable into handlers with per-stream locks never held across an
await, decomposed behind the facade type (D33).

**Prompt provider boundary.** Replace with a deferral note: no provider,
slot, or trait in Stage 06; Stage 12 owns the boundary and signatures
(D32). The noninteractive floor from D44 remains.

**Slices and evidence gates.** Slice A gains a new test target (name
recorded by the first Slice A issue; proposal: `console_streams`) with
enumerated cases; `text_output` is regression-only (D39). The first issue
of each slice creates its shared target (D40). Slice C is blocked on
ADR-15 for 06.12-06.14, not generically on POC-05 (D4). Slice D loses
the 06.18 self-block (D3) and gains 06.14 as its only home (D7). All
slice gates use the single active combination (D50): derive is
unconditional and the gate enables `--features json` (D54).

**Decisions required before implementation issues.** Replace the 14-item
list with the package table below: each decision names its owner
artifact, affected substages, and state. Clarify that evidence spikes
may open first (D1). Decision 14 (POC-11) is replaced by the provisional
local matrix (D6).

**Traceability.** Add the 06.19 row; mark 06.02/06.05 partial states
(rendering exists, contract open); record normative mapping 06.06/06.07
to SPEC-16 and 06.16 to the SPEC-20 side (D46); remove `CommandResult`
from the machine truth-table row (D48).

**Completion gate.** Add compiled examples and performance baseline
owned by 06.19 (D42); platform evidence is CI on Linux/Windows plus
recorded manual macOS evidence, unavailable coverage recorded as
incomplete (D41); gates per D50. Rename the "0.1 evaluation" heading to
the public-alpha wording the paragraph already uses.

**Non-goals.** Clarify that Rustdoc for new public APIs and compiled
examples belong to the touching issue (verified in 06.19); only DX
guides defer to Stage 09.

### Part 2 — ADR/SPEC decision packages, in dependency order

Packages are evidence-producing spikes feeding amendments (D1), grouped
by dependency (D2). An implementation issue cites its package; it does
not restate the package decision as its own criterion.

```text
P1 Names + mode API ──► P2 Termination/truth table ──► P3 ADR-15 machine
        │                      │                              protocol
        ├─► P7 Color/capability ┘                              │
        └─► P8 Feature matrix                                  ▼
P4 SPEC-15 commit order ──► 06.18 impl              P5 Exit/failure matrix
P6 Redaction (SPEC-20 side) ──► 07.21 consumes      P9 Routing table (in 06.05)
```

- **P1 Names and mode activation (SPEC-16 amendment plus rename record).**
  Unblocks 06.01-06.04 naming, 06.07 machine gating, 06.11. Inputs:
  D9, D12, D13, D52. Deliverable: `#[cli]` rename with migration note,
  `Console` facade name kept, and the concrete mixed-mode API (global,
  per-call, per-command disable; precedence command > per-call > global).
- **P2 Termination and truth table (SPEC-17 amendment).** Unblocks
  06.08, 06.11. Inputs: D10, D14, D15, D16, D17, D27, D28, D46.
  Deliverable: native-return termination rule in SPEC-17, machine-mode
  payload per return shape (empty for `()`/`ExitCode`, verbatim `String`,
  custom capability rejection, help/version exception).
- **P3 Machine protocol (ADR-15).** Unblocks 06.12, 06.13, and the
  machine rendering aspect of 06.14. Inputs: D4, D5, D20, D21.
  Deliverable: framing format, error fields, secondary-failure folding,
  semver governance; facade owns the document type.
- **P4 Commit order (SPEC-15 amendment).** Unblocks 06.18 implementation.
  Input: D3 plus the ordering-evidence spike. Deliverable: single owner
  (Stage 06), stated delta from render-after-finalization, evidence bar.
- **P5 Exit and failure matrix (runtime specification).** Unblocks
  06.14, 06.17. Inputs: D24, D25, D26, D36, D37. Deliverable: per-platform
  ranges with construction validation, `ExitCode` reduction, reserves,
  and the stream x platform x failure status/diagnostic table.
- **P6 Redaction (SPEC-20 side).** Unblocks 06.16; 07.21 consumes.
  Inputs: D22, D23, D51. Deliverable: typed mechanism owned by the
  facade, guarantee boundary and documented bypass, fail-invocation
  outcome.
- **P7 Color and capability (SPEC-16 mapping).** Unblocks 06.06, 06.07.
  Inputs: D34, D35, D46. Deliverable: ecosystem precedence, injected
  environment snapshot, Windows VT save/restore exception.
- **P8 Provisional feature matrix (recorded in plan/spec).** Unblocks
  06.09-06.11 feature checks. Inputs: D6, D18, D50. Deliverable:
  json on/off x derive on/off as the local matrix, `json` opt-in.
- **P9 Routing table (inside 06.05, recorded to SPEC-16).** Unblocks
  06.05 implementation. Input: D11. Deliverable: level x mode x result
  stream assignment.

Deferred content stays inside its package: ADR-15 framing/fields (P3),
routing content (P9), concrete mode-API shape (P1), classified error and
diagnostic type names (06.15/06.17 issues), and the minimal slices 03.17
consumes (named while applying Part 1).

## Alternatives Considered

The brainstorm weighed the options below without rejecting any on the
author's behalf. The interactive refinement then decided each one; the
disposition column records that outcome. "Rejected by author" entries
cite the deciding item in `concepts_brief.md`.

| Alternative | Disposition | Reason |
| --- | --- | --- |
| One spike per decision | Rejected by author (D1/D2) | Splits coupled decisions (mode, truth table, stderr) across records that can contradict; ADR/SPEC packages in dependency order chosen. |
| Grouped spikes as the decision record | Rejected by author (D1); kept as evidence input only | A spike deliverable is not a normative record; amendments carry the decision. |
| Freeze render-after-finalization without a spike | Rejected by author (D3) | 06.18 must state its delta from implemented behavior with evidence, then amend SPEC-15. |
| Split 06.14 validation/rendering; or home it in Slice C | Rejected by author (D7) | Slice D as sole home avoids two gates for one substage; Slice C consumes standard 0/1/2. |
| Prompt reservation as observable no-op or minimal private slot | Rejected by author (D32) | Both freeze a shape Stage 12 evidence should decide; reservation deferred whole to Stage 12. |
| Fold 06.01 input into 06.03 streams; defer the trait | Rejected by author (D29) | A named Stage 06 consumer exists: the minimal `Console` stdin read API. |
| `CommandOutput` trait in core, or split core/facade traits | Rejected by author (D19/D53) | Facade-owned trait with associated-constant capability; core stays serde-free and one trait avoids duplicate implementations. |
| Scan all writes for secrets; hybrid typed+scan | Rejected by author (D22) | Typed-only guarantee with documented bypass is the only testable reading of "one typed mechanism"; scanning adds false positives on every write. |
| Suppress machine diagnostics; tagged JSON records | Rejected by author (D5) | Folding into the versioned error document preserves secondary failures in one parseable document. |
| JSON in default features; decide after measured cost | Rejected by author (D18/D54) | Opt-in only, minimal text default without serde; derive unconditional, so the stage gate is `--features json`. |
| Composition-root-only, global-flag-only, or per-call activation alone | Rejected by author (D12/D13) | Mixed API chosen, with per-command disable; concrete shape designed in package P1 before dependents. |
| Serialize native `String` as a JSON string; declare per command | Rejected by author (D15) | Verbatim text kept, matching text-path display semantics. |
| Text fallback or post-handler structured error for text-only custom output | Rejected by author (D16) | Rejection before the handler avoids side effects and non-JSON stdout. |
| Help/version to stderr or to a JSON document in machine mode | Rejected by author (D17) | Display text on stdout kept as the recorded exception. |
| Portable u8 range; small 3-125 range | Rejected by author (D24) | Per-platform range validated at construction; truncation risk on Unix documented in P5. |
| Pass `ExitCode` through unvalidated; restrict it to text mode | Rejected by author (D25) | Binary success/failure reduction; specific codes are lost. |
| Reserve signal range on Unix only; no reserve | Modified by author (D26) | Unix reserves 128+n and Windows reserves only 141. |
| Poll readiness in `Console`; fail closed with no data ready | Rejected by author (D31) | Blocking reads kept; only the test harness enforces timeouts. |
| Caller-wins overridden by detection (fail-closed only) | Rejected by author (D30/D44) | Caller wins generally; machine mode is the stated exception for `Console` reads. |
| Minimal color precedence; override plus NO_COLOR only | Rejected by author (D34) | Full ecosystem chain with one injected snapshot. |
| Never mutate Windows console mode; mutate at creation/drop | Rejected by author (D35) | Mutate only when composition owns the terminal, with save/restore. |
| Quiet success on broken pipe; failure 1 for all output failures | Rejected by author (D36) | 141 for stdout broken pipe, 1 for other output failures. |
| `__internal` compatibility shim; migrate without inventory | Rejected by author (D38) | Inventory first, then migrate macros and facade together; a shim would become the forbidden parallel path. |
| Extend `text_output` for Slice A; cases without an assigned target | Rejected by author (D39) | New `console_streams` target; `text_output` is regression-only. |
| Separate target-creation subissue; targets created in 06.19 | Rejected by author (D40) | First issue of each slice creates its target with enumerated cases. |
| CI on all three OSes; local maintainer evidence per OS | Modified by author (D41) | CI on Linux/Windows, recorded manual evidence on macOS. |
| Examples/performance per issue with 06.19 baseline; defer both out of the gate | Rejected by author (D42) | Both verified in 06.19; numeric limits await measurement. |
| Carry plan contradictions in issue Context | Rejected by author (D43) | Plan amended first, as applied above. |
| Keep all three `Command*` names defined; rename the new trait | Rejected by author (D48) | Intermediate alias removed; outcome and facade trait remain. |
| Subissues enumerated upfront; no subissues | Rejected by author (D49) | Parents by default, subissues only for decided splits or size-justified scope. |
| Per-slice feature gates; keep plan `--no-default-features` gate | Rejected by author (D50/D54) | Single stage gate: derive unconditional, `--features json`. |
| Visible marker; silent removal for redacted values | Rejected by author (D51) | Fail the invocation instead of emitting the typed secret. |
| Attribute renamed to `#[globals]` or `#[application]` | Rejected by author (D52) | `#[cli]` chosen; `#[globals]` stutters its option name, `#[application]` collides with `app!`. |
| Capability as separate trait; probe by serializing first | Rejected by author (D53) | Associated constant queryable before the handler runs. |

One brainstorm alternative remains open inside its owning issue rather
than decided here: the overall `Console` architecture (facade versus
free functions, generic versus dynamic dispatch) is recorded in the
06.04 issue from its decomposition and locking decisions (D33), not
pre-judged in this draft.

## Detailed Implementation

This section is the execution list for the drafting task itself. It
enumerates every file this task creates or modifies, with rationale.
Actual issue texts are drafted in `stage06_issue_drafts.md` (created in
this step, after Technical Plan approval). No production code is changed
by this drafting task; implementation files are named as future scope
inside the issue drafts, listed separately below so the boundary is
explicit.

### Files created or modified by this drafting task

- `./concepts_brief.md` — Created. Seven-lens brainstorm synthesis,
  refined interactively with decisions D1-D54. Source for every issue
  draft's context and dependencies.
- `./design_draft.md` — Created and updated per approved section. This
  document; final destination is chosen at finalization (Step 6 gate).
- `./plan/06-console-results-and-errors.md` — Modified (applied after
  Technical Plan approval, decision D43). Records slices (06.14 in
  Slice D only, new 06.19), dependency status table, `#[cli]` rename,
  normative mapping, decision packages P1-P9, slice gates
  (`--features json`, D54), routing/termination ownership, and the
  completion gate owned by 06.19. Rationale: issues must cite a plan
  that no longer contradicts the decisions.
- `./stage06_issue_drafts.md` — Created in this step. The 22 issue
  drafts: parents 06.01-06.19 plus subissues 06.02a (inventory), 06.11a
  (mode API design), and 06.18a (ordering evidence), per D49. Each
  draft carries type/template, exactly one `type:*` label, one
  `complexity:*` label, required sections (plus Observed/Expected/
  Reproduction for the two `fix` issues, Question/Deliverable for the
  three `spike` subissues), observable acceptance criteria, and named
  package/substage blockers. Creation later applies
  `status:needs-review` through the templates; nothing is
  self-promoted to `status:ready`.

### Issue draft index

| ID | Title prefix | Complexity | Blocked by |
| --- | --- | --- | --- |
| 06.01 | `feat:` | medium | P1, 06.04 |
| 06.02 | `improvement:` | high | 06.02a |
| 06.02a | `spike:` | medium | - |
| 06.03 | `feat:` | medium | - |
| 06.04 | `feat:` | high | P1, 06.01, 06.03 |
| 06.05 | `feat:` | medium | P1, 06.02, 06.03 |
| 06.06 | `feat:` | medium | 06.03, 06.04 |
| 06.07 | `feat:` | medium | P1, P7, 06.06 |
| 06.08 | `fix:` | high | P2, 06.02 |
| 06.09 | `feat:` | high | P8, 06.02 |
| 06.10 | `feat:` | medium | 06.09 |
| 06.11 | `feat:` | high | 06.11a, P1, P2, P8, 06.09 |
| 06.11a | `spike:` | medium | - |
| 06.12 | `feat:` | unknown | P3, 06.09 |
| 06.13 | `feat:` | unknown | P3, 06.12 |
| 06.14 | `fix:` | high | P5, 06.08 |
| 06.15 | `feat:` | high | 06.01, 06.03, 06.06 |
| 06.16 | `feat:` | high | P6, 06.02, 06.09, 06.12 |
| 06.17 | `feat:` | high | P5, 06.13, 06.14 |
| 06.18 | `feat:` | unknown | 06.18a, P4, 06.14, 06.17 |
| 06.18a | `spike:` | unknown | - |
| 06.19 | `chore:` | medium | 06.01-06.18 |

### Implementation state

Updated 2026-12-11 as substages land; this section records delivery
state only — the plan traceability table remains the stage record.

- 06.02: **complete**. Issue #10 closed 2026-12-11 after reaching
  `status:ready`; implemented by PR #33 (merged 2026-12-11, commit
  `3e3f57c`), which migrated text rendering behind the single output
  pipeline in `text_output.rs`. The earlier same-title PR #32 was
  closed unmerged and replaced by #33.
- 06.01: **complete** (issue #9, merged via PR #31).
- 06.03: implemented on its feature branch (issue #12, `Streams`
  behind `Console`); delivery pending the issue's `status:ready`
  review gate before its pull request opens.

### Future implementation files named in the issue drafts

Not touched by this task. Listed so reviewers can check that every
issue's scope names real paths (final allowlists are fixed in each
issue at its own refinement):

- `./crates/coconsole/src/text_output.rs` — pipeline migration (06.02).
- `./crates/coconsole/src/lib.rs` — facade exports, `__internal`
  module, alias removal surface (06.02, 06.09).
- `./crates/coconsole/src/application.rs`,
  `./crates/coconsole/src/execution.rs`,
  `./crates/coconsole/src/dispatch.rs`,
  `./crates/coconsole/src/compose.rs` — typed preservation, mode API,
  `Console` injection, pass signatures from the 06.02a inventory
  (06.04, 06.08, 06.11, 06.18).
- `./crates/coconsole/src/commands.rs` — generated call sites (06.02).
- `./crates/coconsole-core/src/outcome.rs` — remove the intermediate
  alias; `CommandError` contract source (06.09, 06.12).
- `./crates/coconsole-macros/src/lib.rs` and
  `./crates/coconsole-macros/src/console.rs` — rename `#[console]` to
  `#[cli]` (06.04); derive in `command.rs`/`descriptor.rs` area (06.10).
- `./crates/coconsole/Cargo.toml` — remove `json` from default features
  (06.11/P8; verified against current `default = ["json"]`).
- New test targets (first issue of each slice creates its target, D40):
  `./crates/coconsole/tests/console_streams.rs` (Slice A, proposed
  name), `./crates/coconsole/tests/command_output.rs`,
  `./crates/coconsole/tests/machine_output.rs`,
  `./crates/coconsole/tests/output_failures.rs`,
  `./crates/coconsole/tests/noninteractive.rs`, plus the minimal
  shared harness support module under `crates/coconsole/tests/`
  (06.03, D45; exact path fixed by 06.03).
- `./crates/coconsole-macros/tests/fixtures/` — derive and bound
  compile-pass/fail fixtures (06.08-06.10).
- Specification amendments in packages P1-P9 (future, not this task):
  `./docs/specifications/runtime-and-io.md` (SPEC-15/16/17),
  `./docs/specifications/configuration.md` (SPEC-20 side),
  ADR-15 record under `./docs/decisions/`, and
  `./docs/specifications/open-evidence.md` trigger updates (POC-04/05).
