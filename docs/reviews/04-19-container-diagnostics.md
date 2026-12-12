# Stage 04.19 — Container resolution diagnostics evidence

Issue [#146](https://github.com/ailuracollective/coconsole/issues/146).
Branch `SiddharthaGF/feat-issue-146` on `86fe766` plus the uncommitted
04.19 changes. Linux 6.18.58.1-microsoft-standard-WSL2 x86_64,
rustc 1.100.1 (20ddd0171 2026-11-25), pinned workspace toolchain.

## Acceptance traceability

| Criterion | Evidence | Verdict |
| --- | --- | --- |
| Missing diagnostics name service and dependency | `missing_dependency_names_service_and_dependency_at_graph_and_runtime` in `crates/coconsole-container/tests/resolution_diagnostics.rs` | Pinned (graph + runtime, rendered text, no source) |
| Duplicate diagnostics name the rejected key; builder stays usable | `registration_diagnostics_name_the_rejected_key_and_keep_the_builder_usable` | Pinned |
| Incompatible diagnostics attribute both sides | `incompatible_dependency_diagnostics_attribute_both_sides`, `resolution_mode_lifetime_and_type_mismatches_name_service_and_found_shape` | Pinned (type, ownership, lifetime, mode) |
| Cycle diagnostics render the full path | `declared_cycle_renders_the_full_path_through_resolution` | Pinned |
| Constructor failure preserves causes; dependency failure attributed | `constructor_failure_preserves_the_cause_chain_typed_and_erased`, `dependency_failure_names_the_declared_dependency_and_keeps_the_chain` | Pinned (typed + erased chains) |
| Cancellation observable and retryable | `cancellation_diagnostics_are_observable_and_retryable` | Pinned for the sync surface; waiter `Cancelled` rendering pinned, production staged for stage 05 |
| Trait-binding replacement rejected by name | `replacement_of_a_trait_binding_is_rejected_by_name` | Pinned |
| Sync-to-async chains render the attributable path | `sync_to_async_chain_renders_the_attributable_path` | Pinned |
| Documented examples compile | `cargo test --doc --workspace --locked` (9 passed) | Passed |
| Minimal-feature result recorded | `cargo check -p coconsole --no-default-features --locked` | Passed; `coconsole-container` declares no features or dependencies |
| Comparable DI cost measurement recorded | `examples/resolution_cost.rs` (restored after cleanup; output below is the earlier recording) | Recorded with limitations |

## Verification commands observed

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — passed.
- `cargo check --workspace --locked` — passed.
- `cargo check -p coconsole --no-default-features --locked` — passed.
- `cargo test -p coconsole-container --locked --test resolution_diagnostics` — 10 passed.
- `cargo test --workspace --locked` — 223 passed, 0 failed (aggregated).
- `cargo test --doc --workspace --locked` — 9 passed, 0 failed.
- `python3 -m unittest discover -s scripts -p "test_*.py"` — 5 tests, OK.
- `python3 scripts/check_architecture.py` — declared boundaries passed.
- `git diff --check` — clean.

## DI cost measurement (release, same process)

Command: `cargo run --release -p coconsole-container --locked --example resolution_cost`

```text
register_freeze_validate_chain_128: 1189477 ns/op over 200 iterations
resolve_transient_typed_no_deps: 10 ns/op over 20000 iterations
resolve_transient_erased_no_deps: 17 ns/op over 20000 iterations
resolve_dependent_typed: 42 ns/op over 20000 iterations
resolve_dependent_erased: 41 ns/op over 20000 iterations
resolve_singleton_first_with_freeze: 751 ns/op over 20000 iterations
resolve_singleton_cached_hit: 56 ns/op over 20000 iterations
resolve_missing_failure: 12 ns/op over 20000 iterations
```

Limitations: single WSL2 host, mean of looped `Instant` runs (no percentiles
or cross-machine claim); manual generated descriptors and hand-written
invokers mirroring the generated patterns, not macro-generated code;
graph validation is cached after the first call (`OnceLock`), so resolve
scenarios amortize validation while `register_freeze_validate_chain_128`
pays registration, freeze, and first validation per iteration. The numbers
compare resolution paths to each other on this host; they are a local
regression signal, not a portable budget.

## Platform and feature coverage

- Linux (WSL2 x86_64): verified above.
- Windows, macOS: **unverified** — no host available in this environment;
  a local Linux pass does not establish behavior there.
- Minimal features: `coconsole --no-default-features` checked; the
  container crate itself has no features to combine.

## Remaining async dependency

Waiter cancellation (`ResolveError::Cancelled`) has no synchronous trigger
yet; its rendering is pinned by the diagnostics suite and its production is
staged for the stage 05 async execution boundary, per SPEC-12 and the
`Resolution diagnostics` section of
`docs/specifications/dependency-injection.md`.
