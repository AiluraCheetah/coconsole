# Architecture decision register

Status: design-input summaries, subordinate to Accepted ADRs and the normative
specifications unless marked pending. These grouped records consolidate the
original 20 choices, 12 additional contracts, and final technical selections;
see the [Precedence](../docs/specifications/README.md#precedence) rules in the
normative specification — a user decision becomes binding only when recorded as
an Accepted ADR and reflected in the specification. See the other reference
documents for rationale and implementation constraints.

## API and composition

- ADR-01: Public component declaration/composition is 100% declarative. No
  parallel manual API or manual factory registration. Ordinary Rust business
  logic, consumer methods and extension traits remain valid. Macro-generated
  code may use public-but-hidden technical contracts.
- ADR-02: Preserve original functions and generate descriptors; register
  explicitly in console.rs. No mandatory discovery. Separate Commands
  (registration) and Console (I/O).
- ADR-03: Effective command name: registration override > explicit annotation >
  inferred kebab-case function name. Aliases optional.
- ADR-04: #[arg] positional, #[flag] option, #[args] explicit argument group,
  unannotated parameters injected. Support direct parameters and grouped
  structs. No Bag or Inject<T> abstraction.
- ADR-05: Root command for applications without subcommands; no mandatory
  console.rs for tiny applications.
- ADR-06: Ordinary sync/async functions initially, no generics or borrowed
  dependency parameters. Metadata static where possible and dynamic where
  necessary.
- ADR-07: Clap selected. Single-character optional short flags; global flags
  before or after subcommands; reject collisions. Built-in help/version, JSON
  according to feature, others opt-in.

## Dependency injection

- ADR-08: Services exclusively annotated constructor functions with generated
  descriptors. No manual factories or struct field injection in initial public
  API.
- ADR-09: Singleton and transient only initially; lazy initialization. T for
  transient, Arc<T> for singleton. Arc<dyn Trait> in MVP for dyn-compatible
  traits.
- ADR-10: Hybrid validation: compile-time declaration checks, pre-execution
  graph checks and runtime resolution checks. No service instantiation to
  validate presence. Missing required dependency is an error. Optional absence
  is None; registered construction failures propagate.
- ADR-11: Reject duplicate registrations; explicit replacement before freeze.
  Freeze registry before execution.
- ADR-12: Failed/cancelled singleton initialization allows later retry; no
  duplicate successful instances. Detect cycles in declared graph and during
  resolution, including concurrent cases.

## Execution and I/O

- ADR-13: Separate sync and async paths. Reject async dependencies, including
  transitive dependencies, for sync handlers. Optional Tokio; current_thread
  default for async, declarative multithread opt-in. Existing runtime
  integration deferred.
- ADR-14: Cooperative cancellation and RAII. Panics retain natural Rust
  behavior; do not turn them into business errors.
- ADR-15: Annotated hook functions and generated adapters. Before registration
  order; after/finally reverse. Failed before prevents handler and finalizes
  initiated hooks. After observes without modifying result. Preserve primary
  error and report secondary finalization errors.
- ADR-16: Composed Console facade; stdout results, stderr diagnostics, stdin
  input. In JSON mode auxiliary messages go to stderr or are suppressed.
- ADR-17: Native returns (), String, ExitCode, compatible Result<T,E>. Custom
  output through CommandOutput, optional derive; JSON gated by features.
  Successful JSON is direct data. Structured errors on stderr. Exit 0 success, 1
  general failure, 2 invalid usage, custom codes permitted.
- ADR-29: Noninteractive Console reads refuse before the source is touched with
  io::ErrorKind::Unsupported and a fixed message ("input unavailable:
  noninteractive mode"); read_line keeps io::Result, EOF stays Ok(0)
  interactively, caller interactivity wins over detection, machine-mode cell
  pending behind #20. ADR-28 is reserved by the approved Stage 08
  test-standardization design.

## Configuration

- ADR-18: TOML only official persistent format. Figment vs lightweight own
  loader determined by equivalent POC/benchmarks. Separate
  loader/store/environment/paths.
- ADR-19: Explicit overrides > environment > project > user > defaults.
  Recursively merge tables and replace arrays. Native platform directories,
  declared local path. Typed config and injectable Environment; optional
  isolated dotenv.
- ADR-20: Cross-process locking and atomic writes where possible. Preserve
  comments, format and unknown fields. Invalid file: error, no mutation. Redact
  secrets; external secret storage optional. Never accidentally persist
  environment-derived values.

## Agents, packaging and quality

- ADR-21: Canonical effective metadata for parser, help and machine
  introspection. Basic JSON metadata; JSON Schema additional feature. Identify
  nonrepresentable custom validations. Explicit independent schema version.
  Skills and MCP deferred.
- ADR-22: Modular workspace: coconsole, core, container, macros, config,
  testing, cli. Macros mandatory in public facade; JSON default and disableable.
  Other capabilities optional; no TUI.
- ADR-23: Consumer owns worker/daemon loops; framework supplies signals,
  cancellation and lifecycle only. REPL deferred pending demand.
- ADR-24: Isolated per-application test container, environment, input and
  output; declarative test-only overrides.
- ADR-25: Relative and absolute performance budgets established after
  benchmarks; CI regression checks with measured tolerances.
- ADR-26: Rust 2024, stable Rust, MSRV determined by needs/dependencies
  (measured: 1.91). Linux/Windows/macOS. Coordinated crate versions initially,
  documented breaking changes in alpha. Public GitHub/crates.io distribution,
  English documentation and Rustdoc. MIT OR Apache-2.0 target.

## Prompt provider

- ADR-27: Interactive prompting is optional. Inquire is the sole official
  provider; third parties may implement the public, provider-neutral
  PromptProvider extension contract without depending on Clap or Inquire. The
  application composition root is the sole declarative registration point
  (including standalone root applications). At most one provider is selected and
  instantiated per application before execution; its identity is immutable for
  the application's lifetime. No command/group overrides, DI replacements,
  hooks, flags, environment/config switches, runtime setters or fallback
  providers. Isolated tests may compose a different application root, never
  replace a running provider. Contracts must be usable without pulling Inquire
  into the dependency graph. Validate capabilities before execution and reject
  duplicate registrations. Exact feature names, signatures and construction
  mechanics require evidence; no parallel manual registration API.

## Superseded decisions and rejected options

- Laravel Rust dependency/fork; public Bag/partial Bag; mandatory Inject
  wrapper; universal Arc injection; silent singleton cloning.
- Manual public API/factories; optional macro feature for public facade;
  automatic discovery as default; struct field injection in MVP.
- Mandatory Tokio or own runtime; custom parser absent fundamental limitation;
  multi-character short options; full middleware initially.
- Mandatory response envelopes; multiple official configuration formats;
  TUI/Ratatui; commercial competition as primary goal.
- Fixed arbitrary performance targets. Earlier examples of 1 MB/2 MB binary, 5
  ms startup and 5 MB peak RAM were illustrative, not accepted budgets.

## Pending evidence

Descriptor representation; trait binding syntax; heterogeneous storage and
Send/Sync/'static boundaries; concurrent cycle/cancellation algorithm; hook
adapter inputs, pairing and edge cases; CommandOutput contract; machine stderr
framing; Figment vs own loader; file locks and atomic-replace portability;
metadata representation; benchmark budgets; exact features/dependency
graph. Do not reopen approved behavior without concrete evidence.

At the time of this design record, the repository had only an MIT license. The
design record did not change the licensing; see the
[repository license statement](../README.md#license) for the applied terms.
