# coconsole-config

> [!NOTE]
> Coconsole is under active development; APIs, configuration, and
> documentation are subject to change without notice.

Planned configuration support for Coconsole applications: typed
configuration, environment and path resolution, and TOML load/store,
kept separate from CLI parsing and from the composition contracts in
`coconsole-core`. None of it is implemented yet; see the status
below before depending on this crate for configuration.

## Status

Scaffold: this crate currently contains only its crate-level
documentation. No public items are implemented yet, and there is
nothing to configure through it. The responsibility split below is
the planned boundary (Stage 07), not implemented behavior.

## Planned responsibilities

| Area | Planned responsibility |
| --- | --- |
| Loader | Read and decode configuration sources (TOML is the official persistent format) |
| Store | Write back preserving comments, format, and unknown fields; invalid input never mutates |
| Environment | Injectable environment access with layered precedence (explicit overrides > environment > project > user > defaults) |
| Paths | Native platform directories and declared local paths |

## Boundaries

- **No CLI parsing**: flags and arguments belong to the facade
  parser, never to configuration loading.
- **No composition contracts**: command/service declarations live in
  `coconsole-core`; this crate only supplies typed configuration
  values to the application.
- **No eager adoption**: serde/TOML dependencies land with the
  implementation that needs them, not before.

## Verification

From the repository root, with the pinned toolchain:

```sh
cargo test -p coconsole-config --locked
cargo clippy -p coconsole-config --all-targets --locked -- -D warnings
```

See the [crate boundaries](../../docs/architecture/crate-boundaries.md)
for the allowed dependency graph, the
[configuration specification](../../docs/specifications/configuration.md)
for the requirements, and the
[Stage 07 plan](../../plan/07-configuration-and-environment.md) for the
implementation sequence.
