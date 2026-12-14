# Workspace crate boundaries

This is the allowed direct dependency graph, not a list of dependencies to
install. An edge grants permission only when the crate actually uses it.

## Direct internal edges

An arrow points from a consumer to a dependency. The table is an allowlist;
unlisted internal edges are forbidden in every target and feature combination.
No internal Cargo build-dependency edges are planned. Additional crates or
edges require a documented need and architectural review before adoption.

| Consumer | Responsibility | Allowed normal internal dependencies | Allowed internal dev dependencies |
| --- | --- | --- | --- |
| `coconsole-core` | Parser- and runtime-neutral contracts for commands, metadata, execution and failures | None | None |
| `coconsole-container` | Service registry, graph validation, ownership and resolution; no command dispatch | `coconsole-core` | `coconsole-core`, `coconsole-test-support` |
| `coconsole-config` | Typed configuration declaration (07.03 implemented), format-neutral source adapter contract and default TOML file adapter (07.04 implemented), injectable environment snapshot and source adapter (07.08 implemented), native application path resolution (07.14 implemented; the config -> `coconsole-core` edge carries the `ApplicationIdentity` slug, and `dirs` is confined to `src/paths.rs`), SPEC-19 merging on the ADR-33-selected `config` engine behind a stamped-source wrapper (07.11 implemented), environment mapping, TOML load/store (planned beyond those surfaces); no CLI parsing | `coconsole-core`, `coconsole-validation` (optional behind the off-by-default `validation` feature) | `coconsole-core`, `coconsole-validation` |
| `coconsole-validation` | Reusable primitive validation rules shared by configuration and (later) command input: garde-backed per-type entry points (1:1 with garde's rules; feature-gated garde rules behind same-named features, `full` opts in), `ValidationError`, and the `Validator` contract | None | None |
| `coconsole-macros` | Procedural macros and generated descriptor/invocation adapters | `coconsole-validation` (`macro-support` feature only, host-side) | `coconsole`, `coconsole-config`, `coconsole-validation` (dev-only, UI tests) |
| `coconsole` | Public declarative facade, composition, Clap adapter and optional runtime wiring | `coconsole-core`, `coconsole-container`, `coconsole-config` (optional), `coconsole-macros` (required host proc macro) | `coconsole-core`, `coconsole-container`, `coconsole-config`, `coconsole-macros`, `coconsole-test-support` |
| `coconsole-testing` | Isolated application fixtures and assertions | `coconsole`, `coconsole-core` | `coconsole`, `coconsole-core` |
| `coconsole-test-support` | Shared harness helpers (bounded waits, stream fixtures) for in-repo tests; dev-only leaf, never published | None | None |
| `coconsole-cli` | Scaffolding and developer tools; no consumer runtime role | `coconsole` | `coconsole`, `coconsole-testing` |

A dependency on a proc-macro crate is normally a Cargo dependency, compiled for
the build host rather than linked into the consumer binary as runtime logic. Put
end-to-end facade/macro coverage in downstream fixtures or the testing crate,
not a reverse dev edge from the facade or macros to testing. One valid
topological order is test-support, core/macros/validation,
container/config, facade, testing, then CLI (including dev edges).
The normal graph reachable from the public facade must never
include testing, test-support, or CLI. Core must not
acquire Clap, Tokio, or the facade; container may read core contracts but not
command internals. Config does not depend on Clap or the parser adapter.

Configuration declaration placement (#99, 07.03): `#[derive(Config)]`
lives in `coconsole-macros` and is re-exported by the facade with
every other derive; the `Config` trait and `FieldMetadata`
live in `coconsole-config`. The reusable validation rules —
per-type `types::*` entry points delegating to garde,
`ValidationError`, and the `Validator` contract — live in
the independent `coconsole-validation` crate (no internal
dependencies), which config depends on and re-exports
(`types`, `ValidationError`, `Validator`) so generated code
keeps naming this crate's paths and other consumers
(command input later) can validate without config. The
`#[validate(...)]` expansion lives in
`coconsole-validation` (`macro_support` module behind its
`macro-support` feature; macros depends on it with default
features off so garde stays out of host and consumer trees)
and generated code calls those entry
points through config's re-export; the same attribute on
`Args` fields and `#[command]` parameters generates calls
through the consumer's own `coconsole-validation` dependency
and runs at bind/invoke time, before the handler. Evidence: `cargo tree -p
coconsole-config -e normal,build` shows `coconsole-validation`
internally when its `validation` feature is on, and `cargo tree -p
coconsole-macros -e normal` shows only `coconsole-validation`
without garde (the `macro-support` feature only) — the new
edges are config -> validation (optional, feature-gated),
macros -> validation (`macro-support` only, host-side), and
the dev-only macros -> config fixture edge in the table above,
so no cycle exists and configuration never depends on the
facade. Rejected: trait in the facade (would
force `coconsole-config -> coconsole` to consume it), the config
crate re-exporting the derive (a normal `coconsole-config ->
coconsole-macros` edge beyond its allowed `coconsole-core`
dependency), and automatic nested-struct detection via
autoref-specialization hidden ABI (explicit `#[config(flatten)]`
instead).

## Generated versus supported interfaces

Annotated functions and explicit composition of generated descriptors are
the supported public API. Generated code may access public-but-hidden
technical contracts through the facade. Generating such a reference does
not create a Cargo dependency from the macro crate back to the facade or
permit handwritten component adapters or manual factories. Do not promise a
specific hidden module name. The hidden path is a coordinated generated-code
ABI, not a supported extension API.

## Features and audit

- The facade always includes macros. The `json` feature is opt-in
  only (#19, #20): it is not part of the default feature set (the
  minimal text-only set), and the architecture guard asserts it is
  declared with exactly the optional `serde_core`/`serde_json`
  serializer pair and absent from `default`. Enabling it installs
  the reserved `--json` machine flag and machine rendering and
  backs derived JSON-capable custom output; with the feature off no
  serializer resolves and machine mode is unavailable. A reserved
  feature declares a feature name without providing the
  corresponding behavior and does not make that behavior available.
- Synchronous minimum builds do not require Tokio. Async is optional;
  multithreading is a separate declarative opt-in. Configuration and full
  schema support are optional. No TUI feature exists or is planned.
- The facade's `tokio` feature is the optional Tokio capability: an
  optional normal dependency of `coconsole` only, adding the `current_thread`
  `run_tokio` entries. It is not a default feature, core never depends on
  Tokio, and the architecture guard asserts that minimal/default facade trees
  resolve no Tokio while the `tokio`-feature tree does.
- The facade's `tokio-multithread` feature implies `tokio` and enables
  Tokio's `rt-multi-thread`, adding the `tokio_multithread` opt-in —
  `Application::tokio_multithread()` on the draft and, symmetrically,
  `tokio_multithread(&mut self)` on both composed types: applications that
  declare it run on a `multi_thread` runtime, all others keep
  `current_thread`. It is
  not a default feature, and the architecture guard asserts its declaration
  and resolved Tokio path the same way as the `tokio` feature.
- The facade's `signals` feature is the optional
  signal-to-cancellation bridge: an optional normal `ctrlc` dependency of
  `coconsole` only (with its `termination` support), adding the
  `Application::signals()` opt-in. It is not a default feature; core never
  depends on `ctrlc`, and the architecture guard asserts that
  minimal/default facade trees and the core tree resolve no `ctrlc` while
  the `signals`-feature tree does.
- The facade's `json` feature is the serializer for derived
  JSON-capable output (#19): optional `serde_core` and `serde_json`
  dependencies of the facade only, core never depends on serde, and the
  architecture guard asserts that the minimal facade tree resolves no
  serde package while the `json`-feature tree does.
- Exact dependency versions and feature wiring are implementation details.
  A declared optional dependency or feature is not proof that it is absent
  from a resolved graph: another selected package can enable it.
- `coconsole-test-support` is a dev-only leaf:
  facade and container test targets dev-depend on it for the shared
  harness (one bounded-wait implementation, stream fixtures, bounded
  execution). It has no internal dependencies, is never
  published, and must never appear in a normal resolved graph.

Inspect declared edges, including `kind`, `optional`, `target`, and package
identity:

```sh
cargo metadata --format-version 1 --no-deps
cargo tree -p coconsole --no-default-features -e normal,build,features
cargo tree -p coconsole -e normal,build,features
cargo tree --workspace --all-features -e normal,build,features
```

Compare the separate minimal, default, and unified workspace outputs, not just
the all-features tree. For optional feature paths that actually exist, add
individual Cargo invocations per feature and target. Audit transitive edges
and host/build dependencies as well as direct ones. The architecture guard
is a repeatable check with a forbidden-edge fixture and adds no runtime
tooling dependencies.

## References

### Design baseline

- [ADR-22](../decisions/ADR-22.md) and
  [SPEC-22](../specifications/quality-and-packaging.md#spec-22) define the
  design baseline.
- Stage [00.05](../../plan/00-project-foundation.md#substages) specifies the
  boundary; [00.08](../../plan/00-project-foundation.md#substages) enforces
  it with a repeatable guard and a forbidden-edge fixture.
- The [feature and dependency POC](../specifications/open-evidence.md#poc-11)
  evaluates the effective graph. Exact dependency versions and feature wiring
  are implementation/POC work.
- The [macro POC](../specifications/open-evidence.md#poc-01) verifies the
  facade hidden paths and signatures used by generated code.

### Feature history

- #200 — the facade `tokio` feature as the optional Tokio capability.
- #201 — the facade `tokio-multithread` feature implying `tokio`.
- #308 — `tokio_multithread(&mut self)` as the symmetric composed-type
  opt-in.
- #212 — the facade `signals` feature as the signal-to-cancellation bridge.
- #19 — the facade `json` feature as the optional `serde_core`/`serde_json`
  serializer behind the unconditional `CommandOutput` derive.
- #307 and the [ADR-22 amendment](../decisions/ADR-22.md) —
  `coconsole-test-support` as a dev-only leaf.
