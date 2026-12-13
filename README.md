# coconsole

> [!NOTE]
> Coconsole is under active development; APIs, configuration, and
> documentation are subject to change without notice.

Coconsole is a declarative Rust framework for console applications.
Commands are declared with attributes such as `#[command]`; macros
generate descriptors, `coconsole-container` provides dependency
injection, and async execution is optional — a synchronous
application remains usable without Tokio.

## Overview

- Coconsole provides declarative commands with generated descriptors,
  dependency injection through `coconsole-container`, and optional async
  execution without a Tokio requirement.
- The Cargo workspace has seven members (`coconsole`, `coconsole-core`,
  `coconsole-container`, `coconsole-macros`, `coconsole-config`,
  `coconsole-testing`, and `coconsole-cli`). The development-only
  `coconsole-internal-tools` crate is excluded from the workspace.
- The `coconsole-cli` developer binary reports that developer tooling is
  unavailable and exits with failure; declarative commands are exercised
  through the library API and the test suite.

## Building

Consumers need stable Rust 1.91 or newer: that is the declared MSRV
(`rust-version` in every crate manifest), proven by the MSRV CI job.
To build this repository, install the newer pinned development
toolchain as described in [Development](docs/development.md), and
see [Local quality checks](docs/quality.md) for the full
verification gate, including `cargo test --workspace --locked`.

## Documentation

- [Normative specification](docs/specifications/README.md) — approved
  requirements.
- [Architecture decision records](docs/decisions/README.md) — accepted decisions
  and their history.
- [Architecture and workspace boundaries](docs/architecture/README.md) — crate
  graph and dependency rules.
- [Implementation plan](plan/README.md) — stage and substage breakdown.
- [GitHub milestones and blockers](docs/planning/github-work.md) — milestone
  mapping and blockers.
- [Design references](references/README.md) — design input, subordinate to the
  specifications and ADRs.
- [Open evidence register](docs/specifications/open-evidence.md) — unresolved
  decisions and required proof-of-concept evidence.

## License

Coconsole is licensed under either the [MIT License](LICENSE-MIT) or the
[Apache License, Version 2.0](LICENSE-APACHE), at your option.

Unless you explicitly state otherwise, contributions intentionally submitted
for inclusion in Coconsole are offered under both licenses on the same terms.
Existing third-party licensing and notices are not changed.
