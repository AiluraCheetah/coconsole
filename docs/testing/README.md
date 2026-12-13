# Coconsole testing catalog

Layer A (internal test organization, Stage 00.08) is implemented and
enforced; Layer B (consumer testing tools, Stage 08) remains gated
and pending — see the traceability gaps below. Normative standard:
the "Test organization" section in `docs/quality.md`. Design:
`docs/designs/standardizing-tests-and-stage-08-testing-tools.md`.
Isolation strategies: ADR-30 (Proposed).

## Architecture and categories

| Category | Canonical location | Purpose |
| --- | --- | --- |
| Unit | `crates/<crate>/src/` (`#[cfg(test)]`) | Private details, algorithms, local invariants |
| Integration | `crates/<crate>/tests/*.rs` (+ `tests/common/`) | Public contracts and realistic scenarios |
| Contract/compatibility | Macro fixtures (`tests/ui.rs` trybuild + `run-fixtures.py` specials), doctests, downstream fixture packages | Public API, macro diagnostics, consumer spellings |
| Property | `crates/coconsole-container/tests/graph_properties.rs` | Generated-input invariants with by-construction oracles |
| Concurrency | Container suites (`concurrent_initialization`, `async_singleton_wakeup`, `singleton_*`) + facade cancellation suites | Singleton/waiter/cancellation correctness under real threads |
| Regression/system | `*_regressions.rs`, cross-crate lifecycle suites, subprocess probes | Defect-specific and multi-component scenarios |

## Ownership and support homes

| Crate | Unit tests | Integration | Support homes |
| --- | --- | --- | --- |
| `coconsole` (facade) | `src/**` (72 `#[test]` grep count) | 45 files / 369 `#[test]` | `tests/common/mod.rs` (exec helpers, `SERIAL`, buffers, counters moved here), `src/test_support.rs` (inline `TEST_LOCK`) |
| `coconsole-core` | `src/**` (48) | — | `src/test_support.rs` (metadata fixtures) |
| `coconsole-container` | `src/**` (36) | 15 files / 81 | `tests/common/mod.rs` (locks, counters, cycle/retry state, dep shorthands), leaf re-exports |
| `coconsole-macros` | `src/**` (54 inline) | `tests/ui.rs` (trybuild, 26 cases) + Python specials (6 runs) | Fixture probe crate (outside workspace) |
| `coconsole-test-support` | `src/lib.rs` (4 + helpers) | — | The leaf itself: bounded waits, `Gate`/`AsyncGate`, `SharedBuffer`, records |
| `coconsole-config`/`-testing`/`-cli` | 0 | 0 | Scaffolds; first tests must be born with `tests/common/mod.rs` (config per design Unit 5) |

Support rules: integration helpers live in `tests/common`, inline
helpers in `src/test_support.rs`; the ADR-22 leaf
`coconsole-test-support` is the sanctioned cross-crate home for
bounded waits, gates, buffers, and records (dev-dependencies only,
zero internal deps). No framework crate dev-depends on
`coconsole-testing`. Facade tests name `__internal` items only
through `tests/common` (TO-INT-01); `internal_contract.rs` is the
one seeded exception (it pins the ABI by name). Locks/counters:
function-local statics for per-test counters, support-module statics
for per-binary state, serialized via the support lock; process-global
classes (env, cwd, streams, signals) follow ADR-30 — today: no env or
cwd mutation exists in the suite at all (grep-verified), streams are
injected, signals run in subprocess probes.

## Feature and platform requirements

- Default run: `cargo test --workspace --locked` (600 passed at
  recording, including doctests and trybuild UI cases; source-level
  `#[test]` grep totals are higher because feature-gated tests are
  compiled out without their features).
- `--no-default-features` (facade minimal), `signals`/`signals,tokio`
  (signal bridge suites), `tokio`/`tokio-multithread` (tokio suites,
  `hook_dispatch_tokio`), `json` (machine-output sections; the
  feature-off truth table is unit-tested in core/facade).
- Platforms: CI build matrix runs the workspace suite on
  Linux/Windows/macOS; the experiments platform probe (unicode paths,
  broken pipe, fs2 locks, real SIGINT) is manual-dispatch evidence,
  not a gate.

## How to run each category

```sh
cargo test --workspace --locked                                  # unit + integration + UI
cargo test --doc --workspace --locked                            # doctests (nextest skips these)
cargo test -p coconsole-container --test graph_properties        # property
PROPTEST_CASES=4096 cargo test -p coconsole-container --test graph_properties  # extended (scheduled CI)
python3 crates/coconsole-macros/tests/run-fixtures.py            # feature-special macro fixtures
python3 scripts/check_test_organization.py --current-substage 00.08
```

## How to add a test

1. Private invariant of one function → colocated `#[cfg(test)]` unit
   test next to it; shared inline helpers go in `src/test_support.rs`.
2. Public behavior or cross-component scenario → the existing
   integration file for that capability area (preferred over a new
   file); new area → new `tests/<capability>.rs` using
   `tests/common` helpers instead of copying locks/counters/builders.
3. Macro diagnostic → fixture source + entry in `tests/ui.rs`
   (bless with `TRYBUILD=overwrite`, review the snapshot) or, for
   per-case features, a `run-fixtures.py` special.
4. Algorithmic invariant over generated inputs → property test with a
   by-construction oracle (see `graph_properties.rs`); persist seeds.
5. Regression → named test (or `*_regressions.rs` file) whose doc
   comment names the defect/invariant it pins; never weaken it into a
   helper that normalizes panics, exit codes, or streams.

## Traceability matrix

| Capability | Primary tests | Category | Features | Assessment |
| --- | --- | --- | --- | --- |
| Declarative composition & registration | `application_composition`, `explicit_registration`, `service_composition`, `handler_injection` | Integration | — | Full |
| Name inference, aliases, collisions | `command_names`, `command_hierarchy`, core metadata units | Unit+integration | — | Full |
| Argument parsing, flags, help | `clap_adapter`, `flag_rules`, `global_options`, `repeatable_value_flags`, parser units | Integration+unit | json (help sections) | Full |
| Sync execution | `sync_execution`, `standalone_root`, execution units | Integration | — | Full |
| Async/Tokio execution | `async_execution`, `tokio_runtime*`, `hook_dispatch_tokio` | Integration | tokio, tokio-multithread | Full (loom model-checking deferred, ADR-30) |
| Cancellation & signals | `cooperative_cancellation`, `graceful_shutdown`, `signal_cancellation` (subprocess) | Integration | signals | Partial — no model-checked concurrency (loom deferred) |
| Lifecycle hooks | `before/after/finally_hook_dispatch`, `lifecycle_hooks`, `lifecycle_integration`, `commit_ordering` (subprocess probe, machine traces, noninteractive pin) | Integration | tokio (async hooks), json (ordering-probe machine traces) | Full |
| DI resolution, singletons, retry | Container `singleton_*`, `async_resolution`, `transient_resolution`, `erased_resolution` | Integration/concurrency | tokio (async) | Full |
| Graph validation & cycles | `dependency_graph`, `dependency_cycles`, `graph_properties` | Integration+property | — | Full |
| Registry freeze & replacement | `service_registry`, `service_replacement`, freeze compile-fail doctest | Integration+contract | — | Full |
| Output text/JSON/machine | `text_output`, `command_output*`, `machine_output` (49) | Integration | json | Full |
| Planned execution | `planned_execution`, `planned_execution_pipeline` | Integration | — | Full |
| Macro diagnostics & ABI | trybuild `ui.rs` (26 cases), Python specials (6 runs), `internal_contract` | Contract | json/tokio-multithread (specials) | Full for adopted surface; semver baseline deferred to first publish |
| Configuration | — (scaffold crate, 0 tests) | — | — | Gap: no implementation to test yet |
| Consumer testing API | — (scaffold crate, 0 tests) | — | — | Gap: Layer B gated (Stage 08) |

Redundancy note: overlap between facade integration and container
unit suites is intentional (different abstraction levels — public
contract vs mechanism); no test was deleted in the Layer A migration
(test-function counts per file are preserved, verified by suite
parity before/after each move).

## File inventory (integration, facade + container)

Facade `tests/` (function counts from grep; responsibilities from test bodies):
`after_hook_dispatch` 3 after-order/failure · `application_composition` 7
invalid composition rejection · `async_execution` 14 async roots/nested/deps ·
`async_execution_regressions` 16 sync-path async rejection paths ·
`before_hook_dispatch` 2 before contract · `builtin_options` 5 help/version
bypass · `clap_adapter` 7 clap translation · `command_hierarchy` 9
routes/aliases · `command_names` 3 overrides/collisions · `command_output` 7
typed natives · `command_output_trait` 6 rendering trait · `commit_ordering` 12
subprocess ordering trace · `console_handler_injection` 1 injected Console ·
`console_streams` 36 stream separation/blocked writer ·
`cooperative_cancellation` 3 token contract · `execution_context` 5 invocation
metadata · `explicit_registration` 2 explicit-only visibility · `fast_paths` 6
no-construction display paths · `finally_hook_dispatch` 8 finally ordering ·
`flag_rule_attributes` 2 attribute conflicts · `flag_rules` 7 parser rule
fixtures · `global_options` 5 global scoping · `graceful_shutdown` 4 shutdown
finalization · `handler_injection` 5 mixed injection · `hook_dispatch_tokio` 4
tokio hook order · `internal_contract` 14 `__internal` ABI pins ·
`lifecycle_hook_adapters` 1 sync/async adapter forms · `lifecycle_hooks` 4
registration metadata · `lifecycle_integration` 11 composed lifecycle ·
`machine_output` 49 JSON documents · `noninteractive` 9 refusal semantics ·
`optional_default_flags` 4 optional defaults · `persistent_application` 4
re-invocation loops · `planned_execution` 5 dry-run/confirm ·
`planned_execution_pipeline` 6 confirmer pipeline · `repeatable_value_flags` 16
repeatable binding · `service_composition` 15 generated-only registration ·
`signal_cancellation` 10 live-signal subprocess · `standalone_root` 3 root
binding · `sync_execution` 4 sync-only dispatch · `text_output` 15 stream
routing, exit-status construction, output-failure matrix · `tokio_multithread`
11 flavor opt-in · `tokio_runtime` 6 current-thread runtime ·
`tokio_runtime_ownership` 5 owned runtimes · `trait_bindings` 11 trait/concrete
equivalence.

Container `tests/`: `async_resolution` 10 async DI · `async_singleton_wakeup` 8
wakeup/cycle protocol · `concurrent_initialization` 4 races/cross-task cycles ·
`dependency_cycles` 4 cycle paths · `dependency_graph` 12 validation paths ·
`erased_resolution` 6 erased transport · `graph_properties` 1 proptest suite ·
`lazy_initialization` 1 reachability · `optional_resolution` 6 absence semantics
· `resolution_diagnostics` 5 error shapes · `service_registry` 4 freeze sealing
· `service_replacement` 9 atomic replacement · `singleton_failure_retry` 7 retry
semantics · `singleton_resolution` 2 shared Arc · `transient_resolution` 2
per-call instances.

## Tooling (summary; rationale in references/qa-toolchain.md)

Adopted: trybuild (UI fixtures), proptest (graph properties),
cargo-nextest (scheduled tier; doctests separate), cargo-hack (feature
matrix), cargo-mutants (scheduled scoped baseline), cargo-llvm-cov
(informational, with Codecov upload). Evaluated and deferred: loom (production
sync would need thread-local/Waker surgery first), cargo-fuzz and
Miri (nightly absent), insta (no snapshot-shaped tests beyond
trybuild's blessed diagnostics today), cargo-semver-checks /
cargo-public-api (no published baseline until first release).
