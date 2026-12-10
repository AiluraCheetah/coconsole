# Vision and scope

Coconsole is named after Coco, the author's dog. It originates in a personal need to build many console applications quickly, but is intended for public distribution and community use. Build console applications, not infrastructure.

## Approved principles

- Rust first, inspiration second: ownership, borrowing, traits, composition and Rust conventions outrank Laravel-like ergonomics when they conflict.
- Human-friendly and AI-friendly: concise declarations, predictable diagnostics, canonical examples, machine-readable metadata and output.
- Lightweight in CPU, startup latency, RAM, disk and compilation costs. Measure against equivalent baselines; avoid mandatory runtimes and unused dependencies.
- Lazy initialization, minimal core, optional capabilities, independent architecture.
- Public source, English documentation, Rustdoc/docs.rs, crates.io, MIT OR Apache-2.0.
- Rust 2024, Linux/Windows/macOS, MSRV determined by actual dependencies (at least 1.85), coordinated crate versions initially, documented breaking changes in alpha, independently versioned machine schemas.

## Scope

Single-purpose console applications, multi-command CLIs, typed arguments, DI, configuration, environment, linear terminal interaction, structured results, testing and introspection. Persistent applications own their loops; framework provides signals, cooperative cancellation and lifecycle primitives only.
TUI is entirely excluded (no Ratatui integration); consumers may independently use TUI libraries. No HTTP framework, ORM, runtime, queue engine, workflow engine or process supervisor. REPL, scoped services, automatic discovery, MCP and skill export are deferred until justified. Prompts/progress and scaffolding are optional capabilities; no advanced generators required initially.
Dogfood candidates: Ailura CLI, AI Factory, Idenumbra CLI and Nombres con Alma CLI. Public adoption is secondary to real usefulness.
