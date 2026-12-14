# Stage 07 — Configuration & Environment

Status: planned. No dates or deadlines.

## Problem

Applications built on the declarative facade need typed configuration
values that arrive from several sources — built-in defaults, a user
settings file, a project-local file, environment variables, and explicit
invocation overrides — without coupling configuration loading to CLI
parsing or to service composition. No layered loading exists yet:
`coconsole-config` carries the 07.03 declaration contract, the
07.04 source adapter contract, the 07.02 typed extraction bridge
over the neutral tree, and the 07.08 environment snapshot
interface; any consumer that needs layered loading today must
still write its own layering, precedence, and persistence rules.

## Goals and Non-Goals

Goals:

- Typed configuration declared through the framework's declarative
  surface, not through a parallel manual API.
- Layered loading with one stated precedence chain (see Proposed
  Architecture), recursive merging, validation, and provenance.
- A source-adapter contract so other developers can add configuration
  file formats without changing the core: Stage 07 ships the contract
  plus the default TOML adapter; further adapters are external.
- Injectable environment access and native platform paths.
- Persistence kept separate from effective loading: editing one selected
  source document without writing the merged view back into it.
- A manual reload operation for long-running (daemon) consumers, with
  no automatic watcher inside the library.

Non-goals:

- Selecting a configuration engine in this document. That is an
  architecture decision record (ADR) decision this stage must
  produce, not presuppose.
- Dotenv support. It is out of Stage 07 scope entirely (07.15): no
  adapter and no precedence layer are defined here. A future dotenv
  source can be implemented externally against the source adapter
  contract without core changes.
- Shipping file-format adapters beyond TOML in Stage 07. External
  adapters implement the source contract; the persisted format stays
  TOML only (SPEC-18, SPEC-20).
- Claiming portable persistence before cross-platform durability
  evidence exists (ADR-20).
- Mandatory Tokio, a TUI, automatic hot reload or file watching,
  schema generation, remote configuration sources, or an external
  secret store.
- Forcing store or engine dependencies on consumers that only load
  configuration.

## Proposed Architecture

Responsibilities split per SPEC-18; dependency candidates below are
evaluation inputs for the ADR gates, not adoptions beyond the decisions
recorded in Alternatives Considered. Dependencies land with the
implementing substage that needs them, never ahead of it.

| Component               | Substages               | Responsibility |
| ----------------------- | ----------------------- | -------------- |
| Source adapters         | 07.04, 07.08-07.10      | Adapter contract; default adapters for TOML files, environment, explicit overrides |
| Loader                  | 07.02, 07.05-07.07, 07.11-07.13 | Typed values, defaults and file layers, merging, validation, provenance |
| Paths                   | 07.14                   | Native platform config directories, declared paths, and test-time root injection |
| Store                   | 07.16-07.21             | TOML edits with semantic preservation, locking, atomic replacement, secret rules |
| Declarative integration | 07.03, 07.22            | Declaration surface and dependency injection (DI) delivery |

### Source adapter contract (extension surface)

The contract other developers implement is defined here:

```rust
pub trait ConfigSource: Send + Sync {
    fn origin(&self) -> SourceOrigin;
    fn load(&self) -> Result<SourceDocument, ConfigError>;
}
```

This sketch is normative in shape only. Exact definitions of
`SourceDocument`, `SourceOrigin`, and `ConfigError`, and the final
synchronous form of `load`, are deliverables of 07.04 together with
the conformance kit, and must land before external adapters depend on
them. A `SourceDocument` is a format-neutral tree of key paths to
values, built on the crate's own `Value` enum (`Null`, `Bool`, `Int`,
`Float`, `String`, `Array`, `Table`; 07.04 decision), so external
adapters do not inherit any file format's value model. `load` is
synchronous unless the 07.04 issue records otherwise.
Merge, validation, and provenance operate only on that neutral tree and
never see file formats. The canonical key path is the declared field
path; each adapter translates its own syntax toward it and imposes
nothing beyond it: TOML keys and tables as written, environment
variables by the 07.09 naming rules, and any external format (for
example JSON) by mappings owned by that adapter. `SourceOrigin`
identifies the winning source
for provenance; errors are redacted by construction (no secret values
in diagnostics). Stage 07 ships the TOML file adapter as the default
(07.04), plus environment (07.08) and explicit-override (07.10)
adapters proving the contract. A conformance test kit
under `tests/` lets external adapter authors validate their adapter
without modifying this crate. The store is not part of the adapter
contract: persisted configuration remains TOML only.

### File boundary and features

Planned layout: `crates/coconsole-config/Cargo.toml` (Modify),
`src/lib.rs` (Modify), `src/source.rs`, `src/adapters/toml.rs`,
`src/environment.rs`, `src/paths.rs`, `src/store.rs`, `src/error.rs`
(Create), tests and the adapter conformance kit under
`crates/coconsole-config/tests/` (Create), ADR outputs as new files
under `docs/decisions/` allocated when produced. No other crate files
are in scope. Features: loading core always includes `serde`, `toml`,
and `dirs`; feature `store` adds `toml_edit`, `tempfile`, and
`fd-lock`. The error type
follows the workspace `thiserror` 2 convention; `dirs` declares no
upstream rust-version and must pass the workspace MSRV 1.91 gate at
adoption (checked 2026-12).

### Effective configuration contract

From highest to lowest precedence (SPEC-19): explicit overrides,
environment, project, user, defaults. Tables merge recursively; arrays
replace rather than concatenate. Flag-to-configuration association is
explicit. Where each layer lives: defaults are compiled into the
application — declared per property in code (`#[config(default = ...)]`
or `Default`), never an embedded document (07.05) — and converted to
the lowest-precedence layer at load; user and project settings are
TOML documents resolved by 07.14 (below); environment values arrive
through the snapshot interface of 07.08 with the naming and coercion
rules of 07.09; explicit overrides arrive as already-typed parser
values bound to fields by 07.10, with presence reported separately
from the value.

File locations are declared, never discovered by upward search. With
no declared path, the convention applies: `config_dir()` plus the
application slug for user settings, the current directory for project
settings. A path declared by the developer — absolute, or relative to
the current working directory at load time — replaces the convention.
An explicit load parameter replaces the declared or conventional
location; it does not add a layer. The file extension is not a format
gate: a path without an extension is parsed by the expected adapter,
which alone decides validity, while a path carrying an extension the
expected adapter does not support (for example `.env` where TOML is
expected) fails before parsing.

Substage IDs are stable identifiers, not execution order. Checkpoints:
07.14 paths are resolved before 07.06/07.07 consume them; merge
semantics (07.11) are defined before layers are declared complete;
secret classification is declared in 07.03 and propagated through
07.09/07.10/07.13 before 07.21 verifies it; the store protocol
(07.17-07.19) is settled before the store API (07.16) is declared
complete.

Passing `--config=<path>` at invocation makes that file the only
file-or-environment source: user, project, and environment layers are
ignored. Explicit per-field flags are not ignored; they still merge
above the `--config` file as the highest layer, and compiled defaults
still fill absent keys.

### Declarative consumer contract

Decided under ADR-01/ADR-04 (no manual component APIs;
`Bag`/`Inject<T>` forms are prohibited): declaration is a derive macro
(07.03) — `#[derive(Config)]` processing `#[config(...)]` for source
and validation metadata (`env`, `path`, `default`, `validate`) plus
the orthogonal `#[secret]` classifier. A flat struct is preferred;
`#[config(path = "db.host")]` declares a canonical nested path, and
nested structs flatten to the same paths equivalently. Secret
classification is orthogonal to source and to the field's type: the
field stays a plain serializable typed value, and the facade
`Secret<T>` remains the output-boundary guardian, unchanged and in
the facade (07.03). Unknown fields split by surface (07.02): loading
ignores them by default with an opt-in strict mode, while the store
always preserves them in the document. Environment naming follows
07.09 (application prefix, `__` per level) unless a field declares an
exact `env` name. Exact trait and type signatures plus
compile-pass/compile-fail examples remain required deliverables of
the 07.03 and 07.22 substage issues before implementation, per the
issue specification in [work management](work-management.md); this
stage plan does not freeze internal surfaces. The extension-facing
source adapter contract above is the exception: it is defined here
because external developers implement it.

Injection (07.22) loads eagerly at composition, before the registry
freezes; a load failure aborts composition with the redacted error.
Manual reload is defined now for daemon-style consumers: `reload()`
re-reads all sources through their adapters, re-merges, and
revalidates off to the side; on success the new snapshot replaces the
old atomically; on failure the previous snapshot stays in effect and
the error is returned redacted. There is no watcher or timer inside
the library — signal handling (for example SIGHUP) remains the
consumer's job. DI hands out a handle to the current immutable
snapshot rather than a frozen copy, so synchronous access serves
async consumers unchanged.

### Validation, provenance, and invalid input

One contract for 07.12, 07.13, and 07.20: syntax, type, and semantic
validation are distinct phases; loading validates before producing a
typed value and editing validates before saving (SPEC-20). Validators
are declared by attribute (`#[config(validate = ...)]`, 07.12).
Diagnostics are owned by the configuration layer — source, field, and
expected type, never secret values — and chain into Stage 06 output
without the configuration layer framing output itself. Provenance is
source-level with a minimal query surface (07.13):
`source_of("db.host")` returns the winning origin and `explain(key)`
returns a redacted account; secret-classified values expose origin
only, never the value. Per-leaf tracking is adopted only on a
demonstrated consumer need. Invalid input fails the whole load
(07.20): a syntax error in any consulted layer aborts loading, while
type and semantic validation run on the merged effective value, so a
bad lower-layer value overridden validly above does not abort; no
effective value is produced on failure, and editing rejects without
mutation.

Decided semantics, with conformance fixtures as deliverables:
unknown fields split load/store (07.02); code defaults defaulted per
property or via `Default` (07.05); the environment is snapshotted per
load or reload, absent falls through, empty is present and coerced,
and a consulted non-UTF-8 value is a load error carrying no
offending bytes (07.08);
naming is application prefix plus `__` per level with an exact-name
per-field override, and coercion follows declared types (07.09);
overrides are typed parser values with presence reported separately
from value, repeated occurrences following the flag's own cardinality
(07.10); engine merge is verified against SPEC-19 fixtures in
ADR-18/07.11, with a bounded corrector wrapper only where the engine
diverges, and provenance derives from per-layer snapshot diffs
(07.11); path resolution is the thin 07.14 resolver consumed by
07.06/07.07.

### Store protocol

The store edits only the selected persistent TOML source; the merged
view is never written back. The edit model is set/remove by key path
over the preserved document tree (07.16), with the typed struct as a
validation view only, never the edit substrate. Preservation is
semantic only (07.17): values, key order, and unknown fields survive
edits, while comments and formatting are best-effort and covered by
no fixture. Edits targeting secret-classified paths are rejected
without mutation (07.21). The transaction protocol,
proven in experiment 01-12 on Linux/tmpfs, is: take a stable
never-unlinked sidecar lock derived from the selected file before
reading; stage the edited document in the same directory copying the
permission mode; sync the staged file; replace; sync the directory;
only then release the lock. Symlink and non-regular components are
rejected with no-follow opens. Failures before commit return an error
without mutating the file; failures after commit are reported as
committed with uncertain durability, never as rolled back. Lock
acquisition waits up to a bounded, configurable timeout; contention
past it is an error without mutation, and no age-based stale
detection exists because the operating-system lock dies with its
holder process (07.19). Which platforms support each step, and the
external-change detection outcome, are ADR-20 evidence owned by 07.18.

### Dependency candidates for Stage 07 only

Maturity/support filter (checked 2026-12): long-lived line with broad
adoption, latest release within 24 months of the check, MIT OR
Apache-2.0, upstream rust-version at most 1.91.

| Area | Candidates | Evidence state |
| ---- | ---------- | -------------- |
| Loading and merging (ADR-18) | `toml` (already in the workspace lock graph), `config` (config-rs) as the selected engine direction, lightweight own merger as fallback | `config` 0.15.x passes the filter but was not compared in experiment 01-11; its SPEC-19 semantics must be proven in 07.01, starting with a timeboxed provenance spike (07.01 decision) before the full fixture suite. `figment` is excluded from evaluation by the filter (0.10 line, no release since 2024-05) |
| Document preservation (ADR-20) | `toml_edit` (already in the lock graph) | Proposed pending ADR-20 evidence. Proven in experiment 01-12 at an older line (0.23) on Linux/tmpfs; retest the locked 0.25. The preservation guarantee is semantic only (07.17); comments and formatting are best-effort |
| Atomic replacement and locking (07.18-07.19) | `tempfile` (already in the lock graph; `persist()` proven in 01-12), `fd-lock` (proposed) | `fd-lock` replaces the experiment's Linux-only libc flock; `fs2` is excluded from evaluation (no release since 2018) |
| Native paths (07.14) | `dirs`, `directories` | Both pass the filter; `dirs` offers a direct `config_dir()` and wider adoption; evaluate in 07.14 |

Locked versions that would ship must be retested in the widened
evidence: `toml` 1.2.3 (experiment 01-11 proved 0.9) and `toml_edit`
0.25 (experiment 01-12 proved 0.23).

## Alternatives Considered

| Alternative | Disposition |
| ----------- | ----------- |
| `config` (config-rs) as the loading/merging engine | Selected direction (maintainer decision). ADR-18 verifies it against SPEC-19 fixtures (precedence, recursive merge, array replacement, provenance surface, typed extraction), starting with a timeboxed provenance spike; if verification fails, the lightweight own merger is the fallback. |
| Lightweight own merger over `toml` values | Fallback if `config` fails ADR-18 verification. Passed the 01-11 prototype contract on older `toml` 0.9 prototype fixtures; carries the merge/provenance correctness burden itself. |
| Figment as the loading/merging engine | Excluded from evaluation on maturity/support grounds. It passed the 01-11 prototype contract, but remains a 0.10 line with no release since 2024-05, and that evidence is one noisy microbenchmark without real files or real environment parsing. |
| Dotenv as an extra precedence layer above environment variables | Out of Stage 07 scope entirely (07.15 decision). No crate is adopted now and no precedence is defined; a future dotenv source is external work against the adapter contract. |
| Shipping YAML/JSON/other format adapters in Stage 07 | Rejected for this stage. The source adapter contract is the deliverable; other developers ship further adapters against it. The persisted format remains TOML only. |
| Unlocked overwrite as the persistence fallback | Rejected. SPEC-20 requires safe replacement or an error without data loss; unsupported platforms must return an error without mutating the file, never silently overwrite unlocked. |
| Hand-written TOML parser for document preservation | Rejected. `toml_edit` is the edit substrate (0.23 proven on Linux/tmpfs in experiment 01-12; the locked 0.25 must be retested under ADR-20), but the Stage 07 guarantee is semantic preservation only (07.17); comment and formatting survival is best-effort. |
| Automatic file watching for reload | Rejected. Reload is an explicit consumer-triggered operation (see Declarative consumer contract); observing files or signals stays outside the library. |

## Risks & Mitigations

- Secret values reaching diagnostics, provenance, or persisted files
  (07.13, 07.21; shared output boundary with 06.16). Mitigation:
  classify secret fields at declaration time via the orthogonal
  `#[secret]` attribute (07.03), carry redacted handles in
  provenance, and reject secret-classified or environment-derived
  values at the store boundary. Configuration fields stay plain
  typed values classified by that metadata; the facade `Secret<T>`
  guarantee covers the output boundary only, so raw strings and
  `Display`-only values outside it remain a documented residual
  risk (SPEC-20).
- Engine choice locked in from prototype evidence (07.01).
  Mitigation: a timeboxed provenance spike first, then ADR-18
  verification with widened comparative evidence before
  implementation issues for dependants.
- Non-portable durability assumptions in the store (07.17-07.19,
  ADR-20). Mitigation: per-platform capability outcomes (committed,
  committed with uncertain durability, unsupported without mutation)
  and no portable claim before persistent-filesystem evidence on Linux,
  Windows, and macOS.
- External edits, lock sidecar removal, and uncooperative writers
  racing a read-modify-write transaction (07.19). Mitigation: advisories
  are documented as cooperating-writer locking; ADR-20 evidence decides
  which platforms support external-change detection before replacement.
- Provenance overhead slowing loads, as observed with Figment in
  experiment 01-11 (07.13). Mitigation: provenance granularity beyond
  source-level requires a demonstrated consumer need, and the interim
  overhead budget is measured in ADR-18 on real files.

## Dependencies and constraints

Prerequisite evidence: 01.11 (engine comparison, experiment 01-11),
01.12 (Linux persistence protocol, experiment 01-12), and 01.15
(platform/feature matrix inputs). The loader has no dependency on the
parser or runtime; the integration substages 07.03, 07.10, and 07.22
depend on the loader contract explicitly, in that execution order.

Blocked-by gates:

- ADR-33 (Accepted), superseding the pending loader determination
  inside ADR-18; produced by 07.01: first a timeboxed provenance
  spike in `config` (does its public surface expose origin by path,
  and what wrapper does it need?), then verify `config` against
  SPEC-19 conformance fixtures — real files at stated sizes, larger and
  heterogeneous shapes, dotted keys, environment mapping cases, merge
  and array-replacement semantics, provenance expectations — using the
  repeated-run median benchmark method of experiment 01-11 extended to
  real files. Criteria (size, startup, memory, maintenance,
  correctness-burden ownership) are recorded and weighted in the ADR;
  numeric budgets are deferred to their ADR-25 owning substages in
  Stage 11. The candidate set is closed at 07.01 start: `config` as
  selected direction, lightweight own merger as fallback. ADR-33 blocks
  implementation issues for the substages that consume engine merge or
  provenance semantics (07.04, 07.11, 07.13); engine-neutral work
  (07.02 types, 07.08 environment interface, 07.14 paths) is not
  blocked by it.
- Dotenv is not a gate: it was removed from Stage 07 scope (07.15).
  No precedence decision is pending, and no dotenv parser or feature
  is planned in this stage.
- ADR-20, produced by 07.18: per-platform lock/replace/sync and
  durability evidence matrix on persistent filesystems. It blocks
  portable claims for 07.17-07.19.
- Stage 04 dependency injection (DI) is a prerequisite of 07.22.
- 06.16 typed secret handling is the shared output-boundary contract
  for 07.21.

Crate: `coconsole-config`. It currently has no dependencies; its
public API is the 07.03 declaration contract. The planned boundary
is a dependency on `coconsole-core` as the only workspace crate,
plus the feature-gated external
dependencies listed under File boundary and features; see the crate
graph in [crate boundaries](../docs/architecture/crate-boundaries.md).

See [approved decisions](../references/decisions.md) and
[master plan](README.md). Dependency notes are planning guidance, not
existing GitHub issue links.

## Substages

| ID | Substage | Deliverable / responsibility |
| --- | --- | --- |
| 07.01 | Configuration engine selection | Timeboxed provenance spike in `config` first, then ADR-33 verification record against SPEC-19 fixtures; lightweight fallback decision if verification fails |
| 07.02 | Typed configuration | Typed structs and Serde contract tests; unknown-field split (load ignores by default with opt-in strict mode, store always preserves) |
| 07.03 | Configuration declarations | `#[derive(Config)]` processing `#[config(...)]` plus orthogonal `#[secret]`; flat preferred with `path`, nested equivalent; facade `Secret<T>` unchanged; exact signatures and compile-pass/compile-fail cases in the substage issue |
| 07.04 | TOML loading | Source adapter contract over the crate's own neutral `Value` enum, default TOML adapter, and external-adapter conformance kit; synchronous `load`; redaction and no-persist constraints apply |
| 07.05 | Default configuration | Lowest-precedence code defaults converted to a base layer at load; optional per-property `#[config(default = ...)]` or `Default`; no embedded document |
| 07.06 | User configuration | User-level source: `config_dir()` convention when undeclared, developer-declared absolute or cwd-relative path otherwise, explicit load parameter replaces the location (after 07.14 checkpoint) |
| 07.07 | Project configuration | Project-local mirror of 07.06 (cwd convention when undeclared, declared absolute or cwd-relative path otherwise); no upward discovery; extension decides validity only as stated in the contract |
| 07.08 | Environment abstraction | Injectable snapshot over `std::env` taken per load/reload; absent falls through, empty is present and coerced, non-UTF-8 is a redacted load error |
| 07.09 | Environment mapping | Application-prefix naming with `__` per level and per-field exact-name override; coercion conformance tables by declared type |
| 07.10 | Explicit overrides | Already-typed parser values bound flag-to-field with presence reported separately; absent means no override, repeated follows the flag's cardinality |
| 07.11 | Configuration merging | SPEC-19 merge verification for the selected engine (recursive tables, array replacement, conflict and dotted-key semantics) plus a bounded corrector wrapper only where the engine diverges; provenance from layer snapshot diffs |
| 07.12 | Configuration validation | Syntax, type, and semantic validation; attribute-declared validators (`#[config(validate = ...)]`) with configuration-owned redacted diagnostics chained into Stage 06 output |
| 07.13 | Configuration provenance | Source-level provenance with minimal query (`source_of`, redacted `explain`); origin only for secret values; per-leaf tracking only on demonstrated need |
| 07.14 | Application paths | Thin resolver: conventions, developer-declared paths, test-time root injection; unavailable `config_dir()` skips the user layer without error (`dirs`/`directories` evaluation) |
| 07.15 | Dotenv integration | Removed from Stage 07 scope (maintainer decision): no adapter, feature, or precedence layer; future work goes through the 07.04 contract as an external adapter |
| 07.16 | Configuration store | Set/remove by key path over the TOML document tree (`toml_edit`); typed struct is a validation view only; secret-path edits rejected |
| 07.17 | TOML document preservation | Semantic preservation guaranteed (values, key order, unknown fields); comments and formatting best-effort without fixtures; document tree is the edit source of truth |
| 07.18 | Atomic persistence | Full staged replacement protocol; produces the ADR-20 evidence matrix; portable claims per platform only with evidence; permission, symlink, and directory-sync acceptance defined |
| 07.19 | Cross-process locking | Stable never-unlinked sidecar lock with bounded configurable wait; timeout/contention are errors without mutation, no age-based stale detection; platform capability evidence under ADR-20 |
| 07.20 | Invalid configuration handling | Fail-whole-load semantics: syntax validated per layer, type/semantics on the merged effective value; edit-time rejection without mutation; fixtured |
| 07.21 | Secret handling | `#[secret]` classification (07.03) propagated through 07.09/07.10/07.13 and verified: redacted diagnostics and provenance, store rejects secret-path edits, facade `Secret<T>` output boundary unchanged |
| 07.22 | Configuration injection | Eager load before registry freeze (failure aborts composition), DI handle to the current snapshot, manual reload with snapshot swap; exact signatures and compile-pass/compile-fail cases in the substage issue (depends on Stage 04 DI) |
| 07.23 | Configuration integration tests | Named cases: invalid syntax/type/semantics, secret leakage, non-mutation on failure, coercion failures, concurrent/external-edit races, unsupported platforms, symlink/permission cases, feature combinations, locked-version retesting; support module, fake environment, temp-path fixtures, multi-process and fault-injection harnesses scoped to locking and commit points under `tests/` |
| 07.24 | Consolidation and audit | Stage audit against integrated code, specifications, ADRs, and evidence (dead/repeated/incomplete/over-engineered code, architectural compliance); every actionable finding becomes a remediation issue, with no inline fixes in the audit pass |

## Traceability

Configuration substages are mostly pending; the 07.03 declaration
surface, 07.04 (source adapter contract and default TOML
adapter), 07.02 (typed extraction over the neutral tree), the
07.08 environment snapshot interface, 07.14 (path resolver), and
07.11 (SPEC-19 merging on the selected engine) are implemented
in the config crate. Layered loading,
merged-configuration validation, provenance, and the store
remain unimplemented. Engine selection is recorded in
[ADR-33](../docs/decisions/ADR-33.md) (Accepted) from the 07.01
evidence in the
[open-evidence register](../docs/specifications/open-evidence.md).
Dotenv is out of scope for this stage (07.15) and carries no pending
precedence decision here.

| Substage | Issue | State | Evidence |
| --- | --- | --- | --- |
| 07.01 | — | evidence recorded; selection accepted | Phase-1 provenance spike and phase-2 SPEC-19 fixtures over real files plus benchmark recorded in [07-01](../experiments/07-01-config-provenance-spike/README.md); engine selection accepted in [ADR-33](../docs/decisions/ADR-33.md) (Accepted); lightweight fallback retained |
| 07.02 | #103 | typed extraction implemented | On the ADR-33 approved engine construction (`config` 0.15.27 stamped values, uniform `try_deserialize`, rebuilt redacted diagnostics) in `coconsole-config` (`typed` module); unknown-field split contracted in `tests/typed.rs` and the facade's downstream `tests/config_typed.rs`; layered loading remains 07.05+; merging landed in 07.11 |
| 07.03 | #99 | declaration surface implemented | ADR-33 (Accepted); `#[derive(Config)]` with trybuild pass/fail fixtures in `coconsole-macros`, declaration contract in `coconsole-config`; placement recorded in crate boundaries |
| 07.04 | #100 | adapter contract + default TOML adapter implemented (`crates/coconsole-config/`); engine adoption landed in 07.02 (typed) and 07.11 (merge) | ADR-33 (Accepted); locked `toml` 1.2.3 retest recorded in the crate README |
| 07.05 | — | pending | ADR-33 (Accepted) |
| 07.06 | — | pending | ADR-33 (Accepted) |
| 07.07 | — | pending | ADR-33 (Accepted) |
| 07.08 | #101 | environment snapshot interface implemented | Injectable snapshot over `std::env` in `coconsole-config` (`Environment`, `ProcessEnvironment`, `EnvironmentSnapshot`) plus the `EnvironmentSource` `ConfigSource` adapter producing a `SourceDocument` from explicit mappings, aligned with the file adapters; opt-in behind the off-by-default `environment` feature (not every application configures from the environment); consulted non-UTF-8 values surface as redacted `ConfigError`s; absent/empty semantics, snapshot consistency, and adapter conformance covered by `crates/coconsole-config/tests/environment.rs` |
| 07.09 | — | pending | ADR-33 (Accepted) |
| 07.10 | — | pending | ADR-33 (Accepted) |
| 07.11 | #104 | SPEC-19 merge verification implemented (`crates/coconsole-config/`): stamped-source wrapper over the neutral contract, in-crate fixture suite, per-layer snapshot diffs, real-file median benchmark | ADR-33 (Accepted); divergences and benchmark recorded in the crate README |
| 07.12 | — | pending | ADR-33 (Accepted) |
| 07.13 | — | pending | ADR-33 (Accepted) |
| 07.14 | #102 | path resolver implemented (`crates/coconsole-config/src/paths.rs`) | Engine-neutral; not blocked by ADR-33; `dirs`/`directories` decision and MSRV 1.91 check recorded in the crate README |
| 07.15 | — | out of scope | Removed from Stage 07 by maintainer decision; any future dotenv source is an external adapter under the 07.04 contract |
| 07.16 | — | pending | ADR-33 (Accepted) |
| 07.17 | — | pending | [POC-08](../docs/specifications/open-evidence.md#poc-08) persistence evidence (Linux only); ADR-20 pending |
| 07.18 | — | pending | POC-08 durability clause pending (ADR-20) |
| 07.19 | — | pending | POC-08 durability clause pending (ADR-20) |
| 07.20 | — | pending | SPEC-20 (invalid-input contract) |
| 07.21 | — | pending | Shared secret handling with 06.16 |
| 07.22 | — | pending | Stage 04 DI |
| 07.23 | — | pending | Evidence gate below |
| 07.24 | — | pending | Mandatory stage audit (master plan) |

## Completion gate

The loading gate can close Stage 07: typed load, merge, validate,
provenance, and DI injection complete under the stated precedence and
merge rules, with the platforms and feature combinations (store
on/off, minimal build) each substage's evidence specifies. The store
gate trails it: 07.16-07.21, and the 07.24 audit of the store, complete
only after ADR-20 evidence for locking, replacement, and durability on
persistent filesystems; no portable claim is made from Linux or tmpfs
evidence alone, and unsupported platforms return an error without
mutating files.

Evidence gate: per-substage measurable acceptance criteria per
[work management](work-management.md); numeric performance budgets are
deferred to the ADR-25 owning substages in Stage 11 until repeated
benchmark evidence exists.
