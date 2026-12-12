# coconsole-testing

> [!NOTE]
> Coconsole is under active development; APIs, configuration, and
> documentation are subject to change without notice.

The planned consumer-facing testing API for Coconsole applications:
an isolated test application, in-process invocation, container and
singleton isolation, declarative service overrides, input/output
simulation, and assertions over results — for application authors
testing their own commands, downstream of the public facade.

## Status

Scaffold: this crate currently contains only its crate-level
documentation. No public items are implemented yet. It stays
experimental until its Stage 08 entry gates pass and at least one
external consumer has migrated to it (see
[Stage 08](../../plan/08-testing-infrastructure.md)).

## Boundaries

- **Downstream only**: this crate may depend on the facade
  (`coconsole`) and `coconsole-core`. Framework crates never depend
  on it — internal tests must pass whether or not this harness
  exists, and a broken harness must never hide a product failure.
- **Public surface only**: it asserts on the supported facade API,
  never on the hidden `coconsole::__internal` ABI.
- **Not the internal harness**: in-repo test infrastructure lives in
  the dev-only `coconsole-test-support` leaf (bounded waits, gates,
  stream fixtures, call records) and per-crate `tests/common`
  modules. The two crates do not share helpers, and internal
  utilities are not copied here without a consumer-facing need.

## Verification

From the repository root, with the pinned toolchain:

```sh
cargo test -p coconsole-testing --locked
cargo clippy -p coconsole-testing --all-targets --locked -- -D warnings
```

See the [crate boundaries](../../docs/architecture/crate-boundaries.md)
for the allowed dependency graph and
[references/qa-toolchain.md](../../references/qa-toolchain.md) for how
this crate relates to the framework's own QA tiers.
