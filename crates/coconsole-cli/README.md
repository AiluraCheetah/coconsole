# coconsole-cli

> [!NOTE]
> Coconsole is under active development; APIs, configuration, and
> documentation are subject to change without notice.

Developer CLI scaffold for Coconsole tooling. No commands are
implemented yet: the binary reports that developer tooling is
unavailable and exits with failure.

## Status

Scaffold only (`src/main.rs`). Declarative commands are exercised
through the library API and the test suite, not through this binary.
The crate is a workspace member so the eventual developer tooling
shares the pinned toolchain and dependency policy; it is not a
consumer-facing CLI and ships no supported command surface today.

```sh
$ cargo run -p coconsole-cli --locked
Coconsole developer tooling is not implemented yet.
# exit status: failure
```

## Boundaries

- **No consumer role**: end-user applications are built on the
  `coconsole` facade library, never by shelling out to this binary.
- **No premature surface**: commands land only with the Stage 10
  tooling design, behind the same declarative model as the library.

## Verification

From the repository root, with the pinned toolchain:

```sh
cargo test -p coconsole-cli --locked
cargo clippy -p coconsole-cli --all-targets --locked -- -D warnings
```

See the [crate boundaries](../../docs/architecture/crate-boundaries.md)
for the allowed dependency graph and the
[Stage 10 plan](../../plan/10-coconsole-cli-and-developer-tooling.md)
for the planned tooling scope.
