# Validation, risks and roadmap

No prototypes or benchmarks have been executed in the design discussion. Approved behavior is not proof of feasibility.

## Required POCs
1. Macros/descriptors: preserve original functions; compile positive/negative cases, visibility, collisions, cfg, renamed dependencies.
2. Heterogeneous parameters/Clap: positional, flags, grouped inputs, injected services, global flags, collision diagnostics.
3. DI ownership: T, Arc<T>, Arc<dyn Trait>, optional resolution, explicit replacements, frozen registry.
4. Concurrent DI: direct/indirect/cross-task cycles, simultaneous initialization, failures, cancellation, retries; no deadlocks.
5. Sync/async: sync binary without Tokio; transitive rejection; current_thread and opt-in multithread; cancellation.
6. Hooks: ordering, before rejection, after observation, primary/secondary errors, cleanup.
7. Outputs: trait coherence, native/custom returns, JSON feature off/on, stdout/stderr framing and exit codes.
8. Metadata: parser/help/schema parity, custom validation disclosure, effective names and versioning.
9. Configuration: compare Figment vs own engine for equivalent merge/provenance/validation, size, memory, latency and maintenance.
10. TOML persistence: locking, atomic replacement, invalid files, comments, unknown keys, secrets and concurrent edits.
11. Testing: isolated application container, environment, input/output, temporary directories, declarative test-only overrides.
12. Performance: compare equivalent Rust std, Clap, Clap+manual DI, Clap+Serde+TOML and Clap+Tokio applications. Measure binary size, peak RAM, startup/execution, allocations, threads, compilation time/disk, dependency count; scale command count (1/10/100/500). Establish absolute and relative budgets after data, CI checks with measured tolerances.
13. Portability: Linux/Windows/macOS, signals, paths, locks, Unicode/OsString, pipes, exit codes, feature matrix.

## Residual implementation questions
Descriptor representation; trait binding syntax; heterogeneous storage; Send/Sync/'static; hook signatures; CommandOutput interface; stderr framing; config engine; platform locking; canonical metadata; exact MSRV; numeric budgets; feature matrix. Also specify root/subcommand rules, parser error formatting, finalization before committing success output, optional environment precedence, and retry behavior. These are proposals/open details, not new approved decisions.

## Audit risks
Scope creep; ownership and DI deadlocks; procedural macro complexity; hidden runtimes; lazy initialization not equivalent to small binaries; feature unification; config read/write conflation; metadata/parser divergence; Clap constraints; public API maintenance; portability. Other blind spots: shell completions, non-UTF8 paths, broken pipes, secrets in shell history, permissions, cancellation, localization, scaffold overwrite safety, child-process signal/exit propagation, dependency security, distribution and update policy. Prioritize real use cases over speculative abstractions.

## Roadmap
0 foundation/specs/POCs; 1 execution core; 2 DI and async; 3 hooks/output/metadata; 4 configuration/testing/scaffolding; 5 dogfooding, benchmarks, portability, docs and alpha release. MVP includes root and grouped commands, typed inputs, DI, optional async, hooks, text/JSON, TOML/env, testing, basic introspection and scaffolding. Advanced prompts/progress, scoped services, MCP/skills and discovery deferred.

## Prompt provider evidence (post-MVP)
Validate root-only registration, duplicate rejection, immutable provider identity, standalone root composition, custom provider without Inquire, no Clap dependency in the provider contract, cancellation, terminal restoration, secret handling, noninteractive and JSON stream safety. Use a test provider and shared conformance tests. Advanced prompt implementation remains deferred.
