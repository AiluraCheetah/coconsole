# Workspace crate boundaries

This is the allowed direct dependency graph, not a list of dependencies to
install. An edge grants permission only when the crate actually uses it.
[ADR-22](../decisions/ADR-22.md) and [SPEC-22](../specifications/quality-and-packaging.md#spec-22)
define the design baseline. Stage [00.05](../../plan/00-project-foundation.md#substages)
specifies the boundary; [00.08](../../plan/00-project-foundation.md#substages)
enforces it. The [feature and dependency POC](../specifications/open-evidence.md#poc-11)
evaluates the effective graph.

## Direct internal edges

An arrow points from a consumer to a dependency. The table is an allowlist;
unlisted internal edges are forbidden in every target and feature combination.
No internal Cargo build-dependency edges are planned. Additional crates or
edges require a documented need and architectural review before adoption.

| Consumer | Responsibility | Allowed normal internal dependencies | Allowed internal dev dependencies |
| --- | --- | --- | --- |
| `coconsole-core` | Parser- and runtime-neutral contracts for commands, metadata, execution and failures | None | None |
| `coconsole-container` | Service registry, graph validation, ownership and resolution; no command dispatch | `coconsole-core` | `coconsole-core`, `coconsole-test-support` |
| `coconsole-config` | Typed configuration, environment and paths, TOML load/store; no CLI parsing | `coconsole-core` | `coconsole-core` |
| `coconsole-macros` | Procedural macros and generated descriptor/invocation adapters | None | None |
| `coconsole` | Public declarative facade, composition, Clap adapter and optional runtime wiring | `coconsole-core`, `coconsole-container`, `coconsole-config` (optional), `coconsole-macros` (required host proc macro) | `coconsole-core`, `coconsole-container`, `coconsole-config`, `coconsole-macros`, `coconsole-test-support` |
| `coconsole-testing` | Isolated application fixtures and assertions | `coconsole`, `coconsole-core` | `coconsole`, `coconsole-core` |
| `coconsole-test-support` | Shared bounded-wait helpers for in-repo tests; dev-only leaf, never published | None | None |
| `coconsole-cli` | Scaffolding and developer tools; no consumer runtime role | `coconsole` | `coconsole`, `coconsole-testing` |

A dependency on a proc-macro crate is normally a Cargo dependency, compiled
for the build host rather than linked into the consumer binary as runtime
logic. Put end-to-end facade/macro coverage in downstream fixtures or the
testing crate, not a reverse dev edge from the facade or macros to testing.
One valid topological order is test-support, core/macros, container/config,
facade, testing, then CLI (including dev edges). The normal graph reachable
from the public facade must never include testing, test-support, or CLI. Core must not acquire Clap, Tokio,
or the facade; container may read core contracts but not command internals.
Config does not depend on Clap or the parser adapter.

## Generated versus supported interfaces

Annotated functions and explicit composition of generated descriptors are
the supported public API. Generated code may access public-but-hidden
technical contracts through the facade, with paths and signatures verified by
the [macro POC](../specifications/open-evidence.md#poc-01). Generating such a
reference does not create a Cargo dependency from the macro crate back to the
facade or permit handwritten component adapters or manual factories. Do not
promise a specific hidden module name. The hidden path is a coordinated
generated-code ABI, not a supported extension API.

## Features and audit

- The facade always includes macros; JSON is default and disableable. Features
  may be reserved in the scaffold without providing the behavior yet.
- Synchronous minimum builds do not require Tokio. Async is optional;
  multithreading is a separate declarative opt-in. Configuration and full
  schema support are optional. No TUI feature exists or is planned.
- The facade's `tokio` feature is the optional Tokio capability (#200): an
  optional normal dependency of `coconsole` only, adding the `current_thread`
  `run_tokio` entries. It is not a default feature, core never depends on
  Tokio, and the architecture guard asserts that minimal/default facade trees
  resolve no Tokio while the `tokio`-feature tree does.
- The facade's `tokio-multithread` feature (#201) implies `tokio` and
  enables Tokio's `rt-multi-thread`, adding the `tokio_multithread`
  opt-in — `Application::tokio_multithread()` on the draft and,
  symmetrically (#308), `tokio_multithread(&mut self)` on both composed
  types: applications that declare it run on a `multi_thread` runtime,
  all others keep `current_thread`. It is
  not a default feature, and the architecture guard asserts its declaration
  and resolved Tokio path the same way as the `tokio` feature.
- The facade's `signals` feature (#212) is the optional
  signal-to-cancellation bridge: an optional normal `ctrlc` dependency of
  `coconsole` only (with its `termination` support), adding the
  `Application::signals()` opt-in. It is not a default feature; core never
  depends on `ctrlc`, and the architecture guard asserts that
  minimal/default facade trees and the core tree resolve no `ctrlc` while
  the `signals`-feature tree does.
- Exact dependency versions and feature wiring are implementation/POC work.
  A declared optional dependency or feature is not proof that it is absent
  from a resolved graph: another selected package can enable it.
- `coconsole-test-support` is a dev-only leaf (#307; [ADR-22 amendment](../decisions/ADR-22.md)):
  facade and container test targets dev-depend on it for one shared
  bounded-wait implementation. It has no internal dependencies, is never
  published, and must never appear in a normal resolved graph.

Once the workspace exists, inspect declared edges, including `kind`,
`optional`, `target`, and package identity:

```sh
cargo metadata --format-version 1 --no-deps
cargo tree -p coconsole --no-default-features -e normal,build,features
cargo tree -p coconsole -e normal,build,features
cargo tree --workspace --all-features -e normal,build,features
```

Compare the separate minimal, default, and unified workspace outputs, not just
the all-features tree. For optional feature paths that actually exist, add
individual Cargo invocations per feature and target. Audit transitive edges
and host/build dependencies as well as direct ones. Stage 00.08 adds a
repeatable guard and a forbidden-edge fixture; it must not add runtime tooling
dependencies.
