# Coconsole architecture

Coconsole is a Rust framework for declaring and composing console applications.
It supports both a single root command and grouped CLIs. It is not a runtime,
process supervisor, queue engine, or TUI framework.

This overview is a navigation aid. The [normative specification](../specifications/README.md)
defines approved behavior. The [decision register](../decisions/README.md)
records its source.

## Composition and execution

An application explicitly composes generated command, service and hook
descriptors. The generated invocation adapter preserves each original function
and bridges between parsed CLI inputs and resolved dependencies. Composition
resolves names and options into effective command metadata. That metadata is the
shared source for Clap behavior, help, completion and introspection.

The application freezes its service registry before execution. A command's
execution path validates the declared dependency graph, without constructing
services, and resolves only what it needs when it runs. Synchronous execution
does not require Tokio. Async execution uses the optional async integration.
Help, version and metadata introspection do not initialize business services or
start an unnecessary runtime. This describes boundaries and prerequisites, not
a total ordering of parsing, validation, hooks, finalization and output.

Services supply application behavior; `Console` mediates input and output.
Configuration is an optional layer for loading effective values and editing
individual persisted sources, not a command-parser responsibility. Consumers
own worker loops; Coconsole provides lifecycle, signals and cancellation
primitives.

## Workspace boundaries

| Crate | Responsibility |
| --- | --- |
| `coconsole` | Public declarative facade, application composition and Clap adapter |
| `coconsole-core` | Parser- and runtime-neutral application composition, command, metadata, execution and result/error contracts |
| `coconsole-container` | Service graph validation and dependency resolution |
| `coconsole-macros` | Declarative attributes/derives, descriptors and generated adapters |
| `coconsole-config` | Typed TOML configuration, environment, paths and persistence |
| `coconsole-testing` | Isolated application fixtures and assertions |
| `coconsole-test-support` | Dev-only shared bounded-wait helpers for in-repo tests; no runtime role |
| `coconsole-cli` | Developer tooling and scaffolding; not a generated application's runtime dependency |

Core does not depend on the facade, Clap or Tokio; the container does not depend
on commands; configuration does not depend on the parser. Testing and
developer tooling are not normal runtime dependencies. The [crate boundary and edge allowlist](crate-boundaries.md) records
the allowed graph and how to inspect Cargo's effective features.

## References

- Stage 01 evidence: the [open evidence register](../specifications/open-evidence.md)
  identifies choices still open.
- [Stage plan](../../plan/README.md) — work sequence, not an API or
  implementation status.
- [SPEC-22](../specifications/quality-and-packaging.md#spec-22) — quality
  and packaging requirements.
