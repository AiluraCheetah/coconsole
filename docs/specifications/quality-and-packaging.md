# Metadata, packaging and quality

Source:
[ADR-21–ADR-26](../../references/decisions.md#agents-packaging-and-quality);
[SPEC-23](runtime-and-io.md#spec-23) is in the runtime specification. See the
[traceability index](README.md#adr-coverage) for related milestones.

## SPEC-21

**Metadata and introspection.** Use canonical effective command metadata for
the parser, human help, completion and machine introspection. Publish basic
JSON metadata with JSON enabled; make full JSON Schema an additional feature.
Version the machine schema explicitly and independently. Expose only
user-provided inputs, not DI parameters or secret values. Effective names,
flags, aliases, types, cardinalities, defaults and representable constraints
must match the actual parser; identify custom validations that cannot be
represented instead of offering false guarantees. Introspection MUST NOT
construct services or start Tokio just to describe a command. Skills and MCP
are deferred; exact discovery invocations and schema layout are not approved.

### SPEC-22

**Workspace and capabilities.** Maintain the seven-crate runtime split described
in the [architecture overview](../architecture/README.md#workspace-boundaries),
plus the dev-only zero-dependency leaf `coconsole-test-support` (ADR-22
amendment, #307) that no normal graph may include. Macros are mandatory for the
public facade, and JSON ships enabled by default but must be disableable. Other
capabilities are optional; the sync-only app has no mandatory Tokio dependency.
Do not expose a TUI capability. Exact Cargo feature names, dependencies and
propagation are open; an optional output derive does not make the framework's
declarative macros optional.

### SPEC-24

**Test isolation.** Each test application gets its own dependency container,
singleton state, environment, input and output. Test-only overrides are
declarative and do not create a production manual injection API. Tests MUST NOT
mutate process-global environment to simulate input. Validate declarations with
positive and negative macro tests and verify introspection against actual
parsing. See [POC-09](open-evidence.md#poc-09).

### SPEC-25

**Performance evidence.** Establish absolute and relative budgets only after
benchmarks against equivalent baselines. CI regression checks MUST use measured
tolerances. Use reproducible profiles and comparable workloads, covering binary
size, startup and execution, memory/allocations, threads, build time/disk,
dependency count and scaling. Earlier numeric examples are not budgets.
See [POC-10](open-evidence.md#poc-10).

### SPEC-26

**Platform and distribution.** Use Rust 2024 on stable Rust, supporting Linux,
Windows and macOS. Declare the MSRV from demonstrated needs and dependencies
and prove it in CI: the current consumer MSRV is 1.91, above the 1.85 Rust
2024 language floor because let-chains (1.88) and `const TypeId::of` (1.91)
are demonstrated needs. Coordinate
crate versions initially and document breaking changes during alpha. Public
distribution targets GitHub and crates.io; documentation and Rustdoc are in
English. The license is MIT OR Apache-2.0; see the
[repository license statement](../../README.md#license). Stage 00.04 must
inherit that exact expression in Cargo manifests (tracked in
[issue #7](https://github.com/ailuracollective/coconsole/issues/7)).
