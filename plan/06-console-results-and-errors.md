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

## Release relevance (0.1 evaluation)

Completing this stage alone does **not** make a 0.1 launch possible. No
document defines a "0.1" distinct from the public alpha: the release event
is 11.20 "Alpha release" in
[Stage 11](11-quality-dogfooding-and-public-release.md), gated on all MVP
deliverables (`dependencies.md:36`). This stage feeds Stages 08 and 09 and
is a prerequisite slice of the path S06 → S08/S09 → S10 → S11
(`dependencies.md:13-24`); Stages 07–11, the Stage 11 audits, benchmarks,
platform/MSRV validation, packaging, and publication are additionally
required. This stage provides evidence only for its own completion gate
below. Do not claim launch readiness from Stage 06 completion.

## Dependencies and constraints

Restated in words (the codes below are substages in other stage files):

- **Hard prerequisites:** 01.09 (POC-04 hook/output-ordering evidence),
  02.05 and 02.07 (core error and result contracts).
- **Coordination, not blockers:** 03.17 (parser integration needs only a
  minimal executor and basic result/output slices) and 05.19 (lifecycle
  integration, co-owned with 06.18). One owner per shared contract; no
  cyclic blockers (`dependencies.md:30-40`).
- **Evidence gates:** POC-04 blocks the 06.18 commit-order decision;
  POC-05 blocks the 06.12–06.14 machine protocol; POC-11 covers the
  feature/platform matrix. Until that evidence exists, those substages are
  specified as constraints plus candidate options plus a test matrix, never
  as invented final contracts (`docs/specifications/README.md` forbids
  implementing unresolved details as approved).
- Advanced prompts, tables, spinners, and progress are deferred optional
  capabilities (Stage 12 / post-MVP), not Stage 06 scope.

See [approved decisions](../references/decisions.md), the
[normative specification](../docs/specifications/runtime-and-io.md), and the
[master plan](README.md). Dependency notes are planning guidance, not
existing GitHub issue links.

## Current state (inventory before new work)

Stage 06 work extends what exists; it must not add a parallel output API.

| Already implemented | Reserved wiring only | Not implemented |
| --- | --- | --- |
| `CommandOutcome`/`CommandError` contracts (`coconsole-core`) | `json` cargo feature (declared, serializes nothing) | `Console` facade type |
| Native-return normalization and text rendering (`crates/coconsole/src/text_output.rs`) | | stdin handling, terminal detection, styling |
| Single process-result policy for standalone/hierarchical runs | | `CommandOutput` trait and derive |
| Exit mapping 0/1/2/custom with late range rejection | | JSON rendering, machine framing, structured error documents |
| | | Redaction, broken-pipe policy, hook-aware output (06.18) |

Two current defects this stage must fix, not carry forward:

- Native returns are erased to `CommandOutcome<String>` before rendering,
  so direct JSON success data (SPEC-17) is impossible on this path until
  the typed value survives to the output layer (06.08/06.11).
- Custom exit codes accept any `u16` and are rejected only at render time
  with an I/O-flavored message; `custom(0/1/2)` collide with success and
  the standard codes. When rendering succeeds, command failures already map
  correctly (`invalid_usage` → 2, representable custom codes retained,
  general failures → 1). What is conflated today is the failure path: any
  render or flush error — including an unrepresentable custom code — falls
  back to exit 1 with a "could not write command result" diagnostic, so an
  output failure is indistinguishable from a general command failure
  (06.14/06.17).

## Naming constraint

`#[console]` already declares global flags in the composition file
(`crates/coconsole-macros/src/console.rs`); 06.04 uses "Console" for the
I/O facade. Disambiguate the two meanings (rename, qualify, or document)
before 06.04 is implemented. Two meanings of one public name is not
acceptable.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 06.01 | Input abstraction | Input interface over std streams; no speculative trait without a named Stage 06 consumer |
| 06.02 | Output abstraction | Output interface; single pipeline, `text_output.rs` migrated behind it, no parallel path |
| 06.03 | Stream management | stdin/stdout/stderr roles; per-test injectable streams, no process-global mutation |
| 06.04 | Console facade | Composed Console; reserve root-only immutable optional prompt provider boundary (ADR-27); resolve the `#[console]` name collision first |
| 06.05 | Text messages | Info, warnings and errors, with decided newline policy |
| 06.06 | Terminal capabilities | Terminal and pipe detection injected at the composition root (`std::io::IsTerminal`); never read process globals per write |
| 06.07 | ANSI styling | Text colors and styles, capability-gated, never in machine mode; color precedence (`NO_COLOR`, `TERM`, explicit override) decided once |
| 06.08 | Native command returns | (), String, ExitCode, compatible Result<T,E>; typed value preserved for JSON; exact `E` compatibility bound decided (no overlapping blanket impls) |
| 06.09 | Custom command outputs | CommandOutput trait with per-type JSON capability; no mandatory serialization for text-only output |
| 06.10 | Output derive | Optional custom output derive; must not make the declarative macros optional |
| 06.11 | JSON serialization | Direct JSON success data (no mandatory envelope); JSON-mode activation mechanism and the return-shape × mode truth table decided first |
| 06.12 | Structured errors | Machine errors on stderr; error object shape is a POC-05-gated decision, versioned like SPEC-21 metadata |
| 06.13 | Machine output protocol | Framing and diagnostic separation; POC-05-gated — NDJSON vs. single document vs. suppressed diagnostics is not approved yet |
| 06.14 | Exit code management | Standard 0/1/2 and custom codes; portable range, validation at construction, clash rules for 0/1/2 |
| 06.15 | Noninteractive execution | Avoid waiting for unavailable human input; triggers (capability, machine mode, pipe/EOF/TTY) and failure classification defined |
| 06.16 | Secret redaction | Prevent sensitive disclosure; one typed mechanism shared with 07.21, enforced before serialization and any stream write |
| 06.17 | Output failure handling | Broken pipes and write errors; per-stream × per-platform policy matrix (quiet success vs. 141 vs. failure) decided and tested |
| 06.18 | Lifecycle integration | Integrate lifecycle and results with 05.19; commit order vs. finally hooks is POC-04-gated |

## Native return line termination

Decided (see the merged native-string newline fix): 06.08 owns
terminal-text termination for native returns. A non-empty `String` is
written verbatim except that one trailing `\n` is added when it is missing;
interior bytes and an existing terminator are unchanged, never doubled.
`()` and an empty `String` write nothing; `ExitCode` writes nothing. The
terminator is framing of the text path only. 06.13 machine framing, when
specified, states its own payload terminator and inherits no decorative
text beyond it. This decision supersedes the earlier "unchanged bytes"
text behavior and is the decided newline policy for 06.05.

## Crate ownership

Core (`coconsole-core`) stays parser/runtime-neutral: outcome and error
contracts only, no terminal behavior, no serialization dependency.
The facade (`coconsole`) owns `Console`, streams, capability detection,
rendering, and JSON. The derive is generated in `coconsole-macros`.
No new crate without architectural review
(`docs/architecture/crate-boundaries.md`). One precise owner per contract
above must be recorded in the implementing issue before code is written.

## Prompt provider boundary

Preserve the root-only immutable provider contract in the Console facade
and noninteractive policy: selected once at the application composition
root, immutable for the application's lifetime, no runtime replacement,
DI replacement, hooks, flags, environment/config switches, fallback
providers, or parser coupling; duplicates rejected; contracts compile
without Inquire in the dependency graph. Do not implement Inquire or
advanced prompts in Stage 06; Stage 12 owns the optional provider
implementation and conformance suite. "Reserve" means the minimal
structural slot plus these rules — exact signatures wait for Stage 12
evidence, not a sketched trait now.

## Slices and evidence gates

The 18 substages are delivered in evidence-keyed slices. A slice is done
only when its gate passes; the stage is not complete early.

| Slice | Substages | Gate | Gate command |
| --- | --- | --- | --- |
| A. Streams and text console | 06.01–06.07 | Injecting streams/capabilities in tests without process globals; existing text behavior preserved | `cargo test -p coconsole --test text_output --locked` |
| B. Returns and custom output | 06.08–06.10 | Typed values reach the output layer; compile-pass/fail tests prove no overlapping impls and no mandatory serde for text-only types | `cargo test -p coconsole --test command_output --locked` and `python3 crates/coconsole-macros/tests/run-fixtures.py` |
| C. Machine output | 06.11–06.14 | **Blocked on POC-05:** framing, error shape/schema version, JSON-mode truth table, whole-stream parseability tests | `cargo test -p coconsole --test machine_output --locked` and `cargo test -p coconsole --no-default-features --locked` |
| D. Hardening and integration | 06.14–06.18 | **06.18 blocked on POC-04:** exit-status and broken-pipe matrix tested on Linux, Windows, macOS; noninteractive tests that cannot hang | `cargo test -p coconsole --test output_failures --locked` and `cargo test -p coconsole --test noninteractive --locked` |

Slice A uses the existing `text_output` target. The `command_output`,
`machine_output`, `output_failures`, and `noninteractive` targets do not
exist yet; each slice creates its target with the cases below, and its gate
command is runnable from that slice onward (Slice C keeps its POC-05
blocked status until the framing decision lands):

- `command_output` (B): a non-`String` success value reaches the output
  layer unstringified; native aliases behave as their underlying types;
  unsupported returns are rejected before the handler runs; text-only
  custom types render without serde in the graph; macro fixtures cover
  derive compile-pass and overlapping-impl compile-fail cases.
- `machine_output` (C): the decided return-shape × mode truth table
  (`()`, `String`, `ExitCode`, `CommandResult`, errors, help/version);
  stdout carries only the direct JSON payload and stderr only the
  versioned structured error in machine mode, so each stream parses whole;
  exit codes 0/1/2 and custom (valid and rejected ranges); diagnostics
  suppressed or tagged per the POC-05 decision; `--no-default-features`
  builds and passes without JSON.
- `output_failures` (D): broken pipe, partial write, and flush failure per
  stream on Linux, Windows, and macOS, asserting the decided status and
  diagnostic (or its absence); unrepresentable custom codes rejected at
  construction; render/flush failures distinct from general failures.
- `noninteractive` (D): pipe with data, pipe at EOF, and open pipe with no
  data all terminate without hanging (harness-enforced timeout); machine
  mode implies noninteractive; a prompt request without available input
  yields the decided classified error; POC-04 ordering traces
  (stdout commit vs. diagnostics vs. finally vs. exit code) once decided.

JSON ships enabled by default but disableable; the output derive is
optional and must not make the declarative macros optional; a text-only
build must not be forced to serialize; sync-only apps need no Tokio
(SPEC-22).

## Decisions required before implementation issues

Per [work management](work-management.md), each issue records its purpose,
non-goals, dependencies, exact behavior, edge cases, tests, and measurable
acceptance criteria. Stage 06 issues additionally may not be opened until
these are decided or explicitly deferred to their POC:

1. `Console` vs. `#[console]` name resolution; `Console` shape, ownership,
   bounds, locking, and handler visibility (06.01–06.04).
2. Migration of `text_output.rs` (including the `__internal` generated-code
   contract) behind the single pipeline (06.02/06.08).
3. Typed-value preservation and `Result<T, E>` compatibility bound (06.08).
4. `CommandOutput` coherence and JSON-capability model (06.09–06.11).
5. JSON-mode activation and return-shape × mode truth table, including
   `()`/`ExitCode` payloads and help/version behavior (06.11).
6. Machine error shape, schema versioning, stderr policy (06.12–06.13, POC-05).
7. Output commit timing vs. finally hooks (06.18, POC-04).
8. Portable exit-code range, construction-time validation, 0/1/2 clash rules (06.14).
9. Broken-pipe/write-failure matrix per stream and platform (06.17).
10. Noninteractive triggers and prompt-failure classification (06.15).
11. Redaction mechanism and the Stage 06/07 ownership split (06.16).
12. Prompt-provider reservation depth (06.04; signatures deferred to Stage 12).
13. Color precedence and Windows ANSI handling (06.06–06.07).
14. Representative feature matrix to test instead of all combinations (POC-11).

## Non-goals

Inquire and any prompt implementation; tables, spinners, progress; TUI;
mandatory Tokio; a mandatory JSON envelope; configuration loading or
persistence (Stage 07); test infrastructure (Stage 08); documentation/DX
(Stage 09); CLI tooling (Stage 10); packaging, benchmarks, and release
(Stage 11); REPL or process supervision; framing guarantees for consumer
writes that bypass framework output APIs; deciding POC-04/POC-05 questions
by fiat in this plan.

## Traceability

States reflect the Current state inventory above: implemented slices are noted per row; everything else is pending until its substage lands. No parallel output API is tracked here.

| Substage | Issue | State | Evidence |
| --- | --- | --- | --- |
| 06.01 | — | pending | — |
| 06.02 | — | pending | `text_output.rs` rendering exists; no Console pipeline yet |
| 06.03 | — | pending | — |
| 06.04 | — | pending | `#[console]` name collision to resolve first (see Naming constraint) |
| 06.05 | — | pending | Text rendering exists; newline policy is this substage's decision |
| 06.06 | — | pending | — |
| 06.07 | — | pending | — |
| 06.08 | — | pending | Defect open: typed value erased before rendering (see Current state) |
| 06.09 | — | pending | — |
| 06.10 | — | pending | — |
| 06.11 | — | pending | — |
| 06.12 | — | pending | POC-05-gated |
| 06.13 | — | pending | POC-05-gated; framing not approved yet |
| 06.14 | — | pending | Defect open: custom-code range validation conflated (see Current state) |
| 06.15 | — | pending | — |
| 06.16 | — | pending | Shared with 07.21 |
| 06.17 | — | pending | — |
| 06.18 | — | pending | Coordination slice with 05.19; POC-04-gated commit order |

## Completion gate

Stage 06 is complete only when all slice gates pass: pipeline-safe output
(broken-pipe and write-failure matrix exercised on Linux, Windows, and
macOS), structured machine errors on stderr with a versioned schema, and
valid direct JSON when framework APIs are used — each asserted by the
per-slice gate commands in the table above (`text_output`,
`command_output`, `machine_output`, `output_failures`, `noninteractive`),
plus compiled examples.

All relevant tests, documentation, dependency checks, portability and
performance evidence must accompany the work. See
[work management](work-management.md).
