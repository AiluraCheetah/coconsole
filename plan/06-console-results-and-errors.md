# Stage 06 — Console, Results & Errors

Status: planned. No dates or deadlines.

## Objective

Provide terminal I/O and predictable human/machine results through one
output policy: stdin for input, stdout for primary results, stderr for
diagnostics (`docs/specifications/runtime-and-io.md`, SPEC-16/SPEC-17).
Every framework write goes through one pipeline — handler value →
normalization → text/JSON rendering → framing → stream write → exit status —
so pipelines stay safe, machine consumers get parseable output, and tests can
capture streams without touching process globals (SPEC-24).

## Release relevance (public alpha)

Completing this stage alone does **not** make a 0.1 launch possible. No
document defines a "0.1" distinct from the public alpha: the release event
is 11.20 "Alpha release" in
[Stage 11](11-quality-dogfooding-and-public-release.md), gated on all MVP
deliverables ([Dependency and execution strategy](dependencies.md),
Parallel work and integration slices). This stage feeds Stages 08 and 09 and
is a prerequisite slice of the path S06 → S08/S09 → S10 → S11
(`dependencies.md:13-24`); Stages 07–11, the Stage 11 audits, benchmarks,
platform/MSRV validation, packaging, and publication are additionally
required. This stage provides evidence only for its own completion gate
below. Do not claim launch readiness from Stage 06 completion.

## Dependencies and constraints

Dependency status at drafting time. Blocked-by edges exist only for open
items; done items are recorded with their evidence, not linked as blockers.

| Item | State | How Stage 06 uses it |
| --- | --- | --- |
| 01.09 (output normalization evidence) | done | Evidence exists in Stage 01; it does not close the POC-04 ordering decision |
| 02.05, 02.07 (core error and result contracts) | done | Contracts in `coconsole-core` are the starting point |
| 05.19 (lifecycle integration) | done | Implemented predecessor (render-after-finalization); 06.18 states its delta and is sole owner of the remaining contract |
| POC-04 commit-order decision | decided (#28) | SPEC-15 P4 amendment (Stage 06 sole owner): deferred retained, zero delta from 05.19; machine/noninteractive evidence extended in #28 |
| ADR-15 machine protocol (POC-05) | open | Decides framing and error schema for 06.12-06.14 only; 06.11 and 06.15-06.17 are coordinated consumers |
| 03.17 (parser integration) | coordination | Consumer of the minimal executor and basic result/output slices; this plan names those minimal Stage 06 slices when the Stage 03 text is checked: the 06.02 pipeline and the 06.08 native-return slice |
| 07.21 (Stage 07 redaction) | coordination | Consumes the facade-owned typed redaction mechanism from 06.16; no Stage 07 blocker for Stage 06 |

Evidence-gated substages are specified as constraints plus candidate
options plus a test matrix, never as invented final contracts
(`docs/specifications/README.md` forbids implementing unresolved details
as approved). Provisional Stage 06 feature matrix, in place of POC-11:
`json` on/off x output derive used/not used; derive itself is
unconditional (no feature gate).

Advanced prompts, tables, spinners, and progress are deferred optional
  capabilities (Stage 12 / post-MVP), not Stage 06 scope.

See [approved decisions](../references/decisions.md), the
[normative specification](../docs/specifications/runtime-and-io.md), and the
[master plan](README.md). Dependency notes are planning guidance, not
existing GitHub issue links.

## Current state (inventory before new work)

Stage 06 work extends what exists; it must not add a parallel output API.

| Already implemented | Reserved wiring only | Not implemented |
| --- | --- | --- |
| `CommandOutcome`/`CommandError` contracts (`coconsole-core`) | `json` cargo feature (derived-output serializer since #19; machine consumption reserved) | `Console` facade beyond the minimal input read (06.04) |
| Native-return normalization and text rendering (`crates/coconsole/src/text_output.rs`) | | terminal detection, styling |
| Minimal `Console` stdin read over `ConsoleInput` (`crates/coconsole/src/console.rs`) | | |
| Single process-result policy for standalone/hierarchical runs | | `CommandOutput` trait and derive |
| Exit mapping 0/1/2/custom with late range rejection | | JSON rendering, machine framing, structured error documents |
| | | Redaction, broken-pipe policy, hook-aware output (06.18) |

Two defects this stage fixes:

- Native returns are erased to `CommandOutcome<String>` before rendering,
  so direct JSON success data (SPEC-17) is impossible on this path without
  typed-value preservation to the output layer (06.08/06.11).
- Custom exit codes accept any `u16` and are rejected only at render time
  with an I/O-flavored message; `custom(0/1/2)` collide with success and
  the standard codes. When rendering succeeds, command failures map
  correctly (`invalid_usage` → 2, representable custom codes retained,
  general failures → 1). The failure path conflates distinct failures: any
  render or flush error — including an unrepresentable custom code — falls
  back to exit 1 with a "could not write command result" diagnostic, so an
  output failure is indistinguishable from a general command failure
  (06.14/06.17).

## Naming constraint

`#[console]` declares global flags in the composition file
(`crates/coconsole-macros/src/console.rs`), while 06.04 uses "Console" for
the I/O facade. The attribute is renamed to `#[cli]` before 06.01-06.04
are implemented; the facade keeps the name `Console` required by SPEC-16.
The rename is a breaking public change and needs a migration note for
existing composition files. Two meanings of one public name is not
acceptable, and documenting the collision does not resolve it.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 06.01 | Input abstraction | Input interface over std streams; named consumer is the minimal `Console` stdin read API |
| 06.02 | Output abstraction | Output interface; single pipeline, `text_output.rs` migrated behind it, no parallel path |
| 06.03 | Stream management | stdin/stdout/stderr roles; per-test injectable streams, no process-global mutation |
| 06.04 | Console facade | Composed Console (handler-injectable, per-stream locks never held across an await); prompt provider deferred to Stage 12; `#[console]` renamed to `#[cli]` first |
| 06.05 | Text messages | Info, warnings and errors; owns message termination and records the routing table (level x mode x result) |
| 06.06 | Terminal capabilities | Terminal and pipe detection injected at the composition root (`std::io::IsTerminal`); never read process globals per write |
| 06.07 | ANSI styling | Text colors and styles, capability-gated, never in machine mode; color precedence (`NO_COLOR`, `TERM`, explicit override) decided once |
| 06.08 | Native command returns | (), String, ExitCode, Result<T, CommandError> only; typed value preserved for JSON; no overlapping blanket impls; compile-time bound plus runtime guard before the handler |
| 06.09 | Custom command outputs | Facade `CommandOutput` trait; JSON capability as associated constant; no mandatory serialization for text-only output; intermediate `CommandResult` alias removed |
| 06.10 | Output derive | Optional custom output derive, unconditional (no feature gate); must not make the declarative macros optional |
| 06.11 | JSON serialization | Direct JSON success data (no mandatory envelope), `json` opt-in only; mixed global/per-call activation with per-command disable designed first; truth table per Slices section |
| 06.12 | Structured errors | Machine errors on stderr; shape decided in ADR-15 for 06.12-06.14; semver string version field; facade owns the document type |
| 06.13 | Machine output protocol | Framing decided in ADR-15; diagnostics and secondary hook failures fold into the versioned error document |
| 06.14 | Exit code management | Slice D only; per-platform custom range validated at construction; 0/1/2 clash rules; native `ExitCode` reduces to success/failure; signal reserves: Unix 128+n, Windows 141 only |
| 06.15 | Noninteractive execution | Caller-supplied interactivity wins; active machine mode makes `Console` reads noninteractive; reads may block, harness enforces timeouts in tests; failure classification defined |
| 06.16 | Secret redaction | Typed values only, at the 06.02 pipeline boundary before serialization and any framework write; a typed secret reaching output fails the invocation; facade-owned, 07.21 consumes |
| 06.17 | Output failure handling | Broken pipe on stdout maps to 141, other write/render failures to failure; distinct diagnostic per class, no retry when stderr itself fails |
| 06.18 | Lifecycle integration | Ordering-evidence spike and SPEC-15 amendment (sole owner Stage 06) before integrating with the implemented 05.19 behavior; implemented in #28 (amendment decided, machine/noninteractive evidence added) |
| 06.19 | Consolidation and audit | Verify slice gates against integrated code, compiled examples and performance baseline; create remediation issues for every finding |

## Native return line termination

06.08 owns terminal-text termination for native returns. A non-empty `String` is
written verbatim except that one trailing `\n` is added when it is missing;
interior bytes and an existing terminator are unchanged, never doubled. `()` and
an empty `String` write nothing; `ExitCode` writes nothing. The terminator is
framing of the text path only. 06.13 machine framing (ratified final by
maintainer decision via stage coordinator 2026-12-11, #23; ADR-28
Accepted, #86) states its own payload terminator and inherits no
decorative text beyond it. This rule covers native returns only;
message termination and routing belong to 06.05. The rule is
recorded in SPEC-17 by amendment (see Decisions) because a plan
section does not originate normative behavior.

## Crate ownership

Core (`coconsole-core`) stays parser/runtime-neutral: outcome and error
contracts only, no terminal behavior, no serialization dependency.
The facade (`coconsole`) owns `Console`, streams, capability detection,
rendering, and JSON. Concrete owners: the `CommandOutput` trait, the
structured error document type and its mapping from `CommandError`, and
the typed redaction mechanism are facade-owned. The derive is generated
in `coconsole-macros` and references the facade trait path. The
`__internal` generated-code contract is owned jointly by the macros and
the facade: inventory of call sites and affected Stage 05 signatures
first, then migration in the same change. `Console` is injectable into
handlers with per-stream locks never held across an await, and is
decomposed behind the facade type so streams, capabilities, renderer,
redactor, and exit policy are not one undivided type. No new crate
without architectural review (`docs/architecture/crate-boundaries.md`).

## Prompt provider boundary (deferred)

Stage 06 does not reserve, sketch, or implement a prompt provider. The
optional provider boundary, its signatures, and its conformance suite
belong to Stage 12, to be decided from Stage 12 evidence. What Stage 06
keeps is only the noninteractive floor: caller-supplied interactivity,
machine mode forcing `Console` reads to fail classified instead of
blocking, and harness-enforced timeouts in tests. No Inquire dependency
enters the graph in Stage 06.

## Slices and evidence gates

The 19 substages are delivered in evidence-keyed slices. A slice is done
only when its gate passes; the stage is not complete early. Every slice
gate uses the single active combination for this stage: `json` enabled
(derive is unconditional, so there is no derive feature to toggle).

| Slice | Substages | Gate | Gate command |
| --- | --- | --- | --- |
| A. Streams and text console | 06.01-06.07 | Injecting streams/capabilities in tests without process globals; existing text behavior preserved | `cargo test -p coconsole --features json --test console_streams --locked` and `cargo test -p coconsole --features json --test text_output --locked` |
| B. Returns and custom output | 06.08-06.10 | Typed values reach the output layer; compile-pass/fail tests prove no overlapping impls and no mandatory serde for text-only types | `cargo test -p coconsole --features json --test command_output --locked` and `python3 crates/coconsole-macros/tests/run-fixtures.py` |
| C. Machine output | 06.11-06.13 | ADR-28 (Accepted, #86; P3 decision): error document framing/schema version `1.0.0`, JSON-mode truth table, whole-stream parseability tests; handler diagnostic capture per invocation (06.13, #23) | `cargo test -p coconsole --features json --test machine_output --locked` |
| D. Hardening and integration | 06.14-06.19 | Exit-status and broken-pipe matrix tested on Linux, Windows, and macOS in CI (macOS results recorded in `experiments/06-17-macos-output-failure`, #88/D41); noninteractive tests that cannot hang | `cargo test -p coconsole --features json --test text_output --locked` and `cargo test -p coconsole --features json --test noninteractive --locked` |

06.14 has exactly one home, Slice D. Slice C consumes the standard 0/1/2
codes. The first issue of each slice creates its shared test target with
the enumerated cases below; acceptance requires the target created with
those cases and the gate green. `text_output` remains the regression
target for prior text behavior only; Slice A's new behavior is proven by
the new `console_streams` target, created by the first Slice A issue.

- `console_streams` (A): injected stdin/stdout/stderr without process
  globals; terminal capability true/false from an injected snapshot;
  styling gated by that snapshot; message routing per the 06.05 table.
- `command_output` (B): a non-`String` success value reaches the output
  layer unstringified; native aliases behave as their underlying types;
  unsupported returns are rejected at compile time and by the runtime
  guard before the handler runs; text-only custom types render without
  serde in the graph; macro fixtures cover derive compile-pass and
  overlapping-impl compile-fail cases.
- `machine_output` (C): the decided return-shape x mode truth table
  (`()`, `String`, `ExitCode`, custom `CommandOutput`, errors including
  folded secondary failures, help/version); `()`/`ExitCode` emit no
  payload and native `String` is verbatim, so stdout parseability is
  asserted for the shapes that emit JSON data, with help/version text on
  stdout as the recorded exception; a typed secret reaching output fails
  the invocation instead of emitting the value; the `json`-enabled build
  passes without JSON in the default feature set.
- `text_output` (D): broken pipe, partial write, and flush failure per
  stream on Linux, Windows, and macOS in CI (macOS results recorded in
  `experiments/06-17-macos-output-failure`, #88/D41),
  asserting 141 for stdout broken pipe, failure for other classes, and the
  distinct diagnostic or its absence; custom codes rejected at
  construction outside the per-platform range; render/flush failures
  distinct from general failures.
- `noninteractive` (D): pipe with data, pipe at EOF, and open pipe with no
  data all terminate without hanging (harness-enforced timeout, minimal
  shared harness owned by Stage 06); machine mode implies noninteractive
  for `Console` reads; a read without available input yields the
  classified error; POC-04 ordering traces (stdout commit vs. diagnostics
  vs. finally vs. exit code) once the SPEC-15 amendment lands.

`json` is opt-in only; the default feature set is the minimal text-only
set. The output derive is unconditional and must not make the
declarative macros optional; a text-only build must not be forced to
serialize; sync-only apps need no Tokio (SPEC-22).

## Decisions required before implementation issues

Per [work management](work-management.md), each issue records its purpose,
non-goals, dependencies, exact behavior, edge cases, tests, and measurable
acceptance criteria. Decisions are recorded in ADR/SPEC amendments first;
evidence spikes may open before implementation issues and produce input
only. Each package names its owner artifact, affected substages, and
state. Packages, in dependency order:

1. Names and mode activation (SPEC-16 amendment plus rename record):
   `#[cli]` rename with migration, `Console` name kept, concrete mixed
   global/per-call/per-command-disable API and precedence. Affects
   06.01-06.04, 06.07, 06.11.
2. Termination and truth table (SPEC-17 amendment): native-return
   termination, machine payload per return shape, `CommandError`-only
   bound, both rejection layers. Affects 06.08, 06.11.
3. Machine protocol (ADR-15): framing, error fields, folding of
   diagnostics and secondary failures, semver governance; facade owns
   the document type. Affects 06.12-06.14.
4. Commit order (SPEC-15 amendment): ordering-evidence spike first,
   sole owner Stage 06, delta from implemented render-after-finalization
   stated. Affects 06.18.
5. Exit and failure matrix: per-platform ranges validated at
   construction, `ExitCode` reduction to success/failure, signal
   reserves, stream x platform x failure status/diagnostic table.
   Affects 06.14, 06.17.
6. Redaction (SPEC-20 side): typed-only guarantee, documented bypass,
   facade-owned mechanism, fail-invocation outcome; 07.21 consumes.
   Affects 06.16 and the 06.02 pipeline boundary.
7. Color and capability (SPEC-16 mapping): ecosystem precedence,
   injected environment snapshot, Windows VT save/restore exception.
   Affects 06.06, 06.07.
8. Provisional feature matrix: `json` on/off x derive used/not used,
   `json` opt-in. Affects 06.09-06.11 checks.
9. Routing table (inside 06.05, recorded to SPEC-16): level x mode x
   result stream assignment. Affects 06.05.

## Non-goals

Inquire and any prompt implementation; tables, spinners, progress; TUI;
mandatory Tokio; a mandatory JSON envelope; configuration loading or persistence
(Stage 07); test infrastructure (Stage 08); documentation/DX (Stage 09); CLI
tooling (Stage 10); packaging, benchmarks, and release (Stage 11); REPL or
process supervision; framing guarantees for consumer writes that bypass
framework output APIs; deciding POC-04/POC-05 questions by fiat in this plan.
Rustdoc for new public APIs and compiled examples are not deferred with DX
guides: they belong to the touching issue and are verified in 06.19.

## Traceability

States reflect the Current state inventory above, including partial
states where behavior exists but the contract is not settled. Normative
mapping: 06.06/06.07 under SPEC-16; 06.16 under the SPEC-20 side shared
with Stage 07; 06.08 termination via the SPEC-17 amendment. No parallel
output API is tracked here.

| Substage | Issue | State | Evidence |
| --- | --- | --- | --- |
| 06.01 | #9 | implemented | `ConsoleInput` trait over std `BufRead` sources consumed by `Console::read_line`; `Console::with_input` injection exercised by the new `console_streams` Slice A target (7 cases); default is buffered process stdin, reads may block (D31), no prompt machinery |
| 06.02 | #10 | implemented | Single internal pipeline in `text_output.rs` (#10): one normalization stage shared by the process and captured entry points, rendering delegated to one body; typed values landed with 06.08 and streams with 06.03/06.04. SPEC-17 records that this slice adds no public output interface by design. (`partial` corrected by the 06.19 audit, #30) |
| 06.03 | #12 | implemented | `Streams` (stdin/stdout/stderr roles) behind `Console` with `with_streams` injection and `write_stdout`/`write_stderr`; shared harness (stream fixtures + bounded timeout) in the dev-only `coconsole-test-support` crate; `console_streams` target extended to 13 cases |
| 06.04 | #13 | implemented | Composed `Console` behind per-stream locks (never held across an await) with capability snapshot; handler injection by value via frozen services; `#[console]` renamed to `#[cli]` with migration diagnostic; prompt provider deferred to Stage 12. Evidence: `console_streams` and `console_handler_injection` targets plus the `cli-migration` macro fixture |
| 06.05 | #14 | implemented | Recording: routing table (level × mode × result) in SPEC-16 (#14). Text mode implemented: `MessageLevel` + `Console::message`/`info`/`warning`/`error` to stderr, terminate-exactly-once behind the `text_output` helper shared with primary/secondary diagnostics; `console_streams` target carries the per-level routing/termination cases. Machine cells recorded (fold into the error document; suppressed on success); implemented with their tests by 06.13 (#23) after the P1 mode API (#20): per-invocation handler diagnostic capture (maintainer decision via stage coordinator 2026-12-11; ADR-28 Accepted (#86)), suppressed on success, folded on failure |
| 06.06 | #15 | implemented | `TerminalCapabilities` snapshot (per-role terminal flags + styling environment) computed once at composition and carried by `Console`; `process()` is the sole process-global reader (D30: caller-supplied wins), tests inject true/false without process globals. Evidence: `console_streams` target extended to 24 cases |
| 06.07 | #16 | implemented | ANSI styling behind `Console` messages: per-role D34 precedence (machine > force variables > `ColorChoice` override > `NO_COLOR` > `CLICOLOR`/`TERM` > stream capability) over the 06.06 snapshot; level colors with reset before the terminator; raw writes and pipeline diagnostics unstyled; `ColorChoice::Machine` is facade-local staging until the P1 mode API (full machine disposition stays 06.13). Windows VT save/activate/restore only for composition-owned process streams (D35; workspace `unsafe_code` relaxed to `deny` with the VT module the single sanctioned site). Evidence: `console_streams` target extended with the per-variable precedence cases plus `cargo check --target x86_64-pc-windows-gnu` |
| 06.08 | #17 | implemented | Typed handler values preserved unstringified to the output layer (`PreservedNative` seam, native aliases by type identity, compile-time bound plus pre-handler runtime guard). Evidence: `command_output` target and native-returns macro fixtures |
| 06.09 | #18 | implemented | Facade `CommandOutput` trait with `JSON_CAPABLE` associated constant and text rendering through the single pipeline (`normalize_command_output` seam for #17); intermediate `CommandResult` alias removed from core, facade surface, and planned-execution signatures (`Result<T, CommandError>`). Evidence: `command_output_trait` target (text-only rendering without serde, capability query and pre-handler guard at trait level, JSON-capable rendering) in default, `--no-default-features`, and `--features json` configurations, plus the `command-output`/`invalid-command-output`/`removed-command-result` macro fixtures. Machine-mode rejection wiring remains #20; the derive remains #19 |
| 06.10 | #19 | implemented | Unconditional `CommandOutput` derive in `coconsole-macros` referencing the facade trait path: bare derive is text-only (`Display` text, capability `false`, no serializer in the graph), `#[coconsole(json)]` opts into JSON capability through the facade-gated serializer with the type's own `Serialize` impl; maintainer decision via coordinator 2026-12-11 recorded in SPEC-17. Evidence: `command_output_trait` derived-text case in default/`--no-default-features`/`--features json` configurations, `output-derive`/`output-derive-json`/`invalid-output-derive` macro fixtures, and the architecture guard asserting no serde in the minimal facade tree |
| 06.11 | #20 | implemented | Mixed-mode activation per SPEC-16 proposal: reserved `--json` global (json feature only), per-call `OutputMode` siblings, `#[command(machine = false)]` command layer, precedence command > per-call > global > text; success truth table through the single pipeline (`()`/`ExitCode` silent, native `String` verbatim, JSON-capable custom renders JSON, text-only rejected pre-handler, help/version display exception). Error rows migrated to the ADR-28 document seam at ordered-merge integration (see 06.12); success termination once is the ratified final framing (maintainer decision via stage coordinator 2026-12-11, 06.13/#23; ADR-28 Accepted, #86). Evidence: `machine_output` target (activation + truth-table + document cases, both feature configurations), `machine-mode`/`invalid-machine-mode` macro fixtures |
| 06.12 | #22 | implemented | ADR-28 (Accepted, #86; P3 maintainer decision 2026-12-11): facade `MachineErrorDocument` (version `1.0.0`) mapping + pipeline machine emission (#22), with activation plumbing wired by #20 at ordered-merge integration: one versioned document as the whole stderr payload, folded secondaries/diagnostics, `error: null` when only secondaries exist, no document on success |
| 06.13 | #23 | implemented | Ratified final framing (maintainer decision via stage coordinator 2026-12-11; ADR-28 Accepted, #86): one payload per invocation terminated exactly once, ADR-28 document as the whole stderr payload on failure; per-invocation handler diagnostic capture (suppressed on success, folded on failure, concurrent invocations never mix). Evidence: `machine_output` whole-stream cases (framing rows, capture fold/suppress/write-through, concurrent isolation, async capture under `tokio-multithread`) plus pipeline diagnostics-parameter pins in `machine_rendering_tests` |
| 06.14 | #24 | implemented | Per-platform custom ranges validated at construction (`CommandError::custom` returns `Result<Self, InvalidCustomCode>`; Unix `3..=127`, Windows `3..=255` excluding `141`; `0`/`1`/`2` and signal reserves rejected); native `ExitCode` reduces to binary success/failure in both renderings (D25); validated custom codes keep their value and the machine document's reported status, with no post-document collapse. Evidence: `text_output` Slice D rows (construction pass/fail per host platform rule) plus standard/custom machine and text-reduction rows in the `output` unit tests, and both platform rules unit-proven in `coconsole-core`; broken-pipe/flush classes are 06.17 (#27) |
| 06.15 | #25 | implemented | Caller-flag cell implemented (#25): `Console::with_interactive(false)` refuses reads with the D44 outcome before the source is touched, pinned by the `noninteractive` tests. Machine-mode cell implemented (#85, behind the #20 seam): an invocation whose resolved mode is machine refuses reads with the same outcome and no caller flag, on sync and async paths, without mutating the composed singleton. (Row corrected by the 06.19 audit, #30) |
| 06.16 | #26 | implemented | Shared with 07.21; typed only; fails the invocation on a typed secret reaching output. Boundary at the normalization stage, pinned in `machine_output`; raw-string bypass documented (D22). (Row corrected by the 06.19 audit, #30) |
| 06.17 | #27 | implemented | Stream x failure-class matrix at the single pipeline rendering stage (D36/D37): immediate stdout broken pipe (write/flush) -> 141, partial write and other stdout write/flush failures -> failure (1), distinct diagnostic per class (text line; folded `error` diagnostic in the machine document), stderr failure stops all further framework writes with the decided status standing and no retry; `Console` consumer writes keep propagating `io` errors to the handler (06.03). Evidence: `text_output` Slice D rows extended with per-class failing-sink rows (status, bytes accepted, diagnostic text, attempt counts) plus machine folding/no-retry pins in the `output` unit tests (`src/output/tests.rs`, `src/output/tests/probes.rs`); synthetic-sink matrix is platform-independent (`ErrorKind::BrokenPipe`) and runs in CI on Linux/Windows/macOS; real-pipe evidence is the Unix CI leg (Linux and macOS in CI) with per-class macOS results and uncovered classes recorded in `experiments/06-17-macos-output-failure` (#88/D41); Windows real-pipe coverage remains recorded as unavailable rather than claimed |
| 06.18 | #28 | implemented | SPEC-15 P4 decided (deferred retained; delta from 05.19: none); `commit_ordering` machine merged traces + noninteractive integrated pin; output-failure commit cells from 06.17 (#56) |
| 06.19 | #30 | implemented | Consolidation/audit executed (#30): per-substage dispositions, quality matrix, compiled-examples check, and performance baseline recorded in `odd/tasks/stage-06-audit.md`; findings tracked as #84–#89. Stage completion is not claimed while they remain unresolved |

## Completion gate

Stage 06 is complete only when all slice gates pass: pipeline-safe output
(broken-pipe and write-failure matrix exercised on Linux, Windows, and
macOS in CI — macOS per-class results and uncovered classes recorded in
[experiments/06-17-macos-output-failure](../experiments/06-17-macos-output-failure/README.md)
(#88/D41) — with unavailable coverage recorded as incomplete),
structured machine errors on stderr with a
versioned schema, and valid direct JSON when framework APIs are used -
each asserted by the per-slice gate commands in the table above
(`console_streams`, `text_output`, `command_output`, `machine_output`,
`noninteractive`). 06.19 verifies the slice gates
against integrated code, checks that compiled examples build, records
the pipeline performance baseline without inventing numeric limits, and
creates separate remediation issues for every actionable finding. The
stage is not consolidated until those findings are tracked.

All relevant tests, documentation, dependency checks, portability and
performance evidence must accompany the work. See
[work management](work-management.md).
