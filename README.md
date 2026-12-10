# coconsole

> [!NOTE]
> Coconsole is in active development and not yet released. APIs,
> configuration, and documentation may change without notice.

Coconsole is a declarative Rust framework for console applications.
Commands are declared with attributes such as `#[command]`; macros
generate descriptors, `coconsole-container` provides dependency
injection, and async execution is optional — a synchronous
application remains usable without Tokio.

## Current state

- Stages 00–02 are complete. Stage 03 is in progress; its original
  completion gate was met for 03.01–03.17, with later additions pending.
- Stage 04 is complete (all substages implemented, including container
  diagnostics 04.19; consolidation audit recorded in
  `docs/reviews/04-consolidation-audit.md`). Stage 05 is in progress
  (completion gate not met), with 05.01 and 05.03–05.13 implemented.
- The Cargo workspace has seven members (`coconsole`, `coconsole-core`,
  `coconsole-container`, `coconsole-macros`, `coconsole-config`,
  `coconsole-testing`, and `coconsole-cli`). The development-only
  `coconsole-internal-tools` crate is excluded from the workspace.
- The `coconsole-cli` developer binary is not implemented yet;
  declarative commands are exercised through the library API and the
  test suite.

## Building

Install the pinned toolchain as described in
[Development](docs/development.md), and see
[Local quality checks](docs/quality.md) for the full verification gate,
including `cargo test --workspace --locked`.

## Documentation

- [Normative specification](docs/specifications/README.md) — approved requirements.
- [Architecture decision records](docs/decisions/README.md) — accepted decisions and their history.
- [Architecture and workspace boundaries](docs/architecture/README.md) — crate graph and dependency rules.
- [Implementation plan](plan/README.md) — stage and substage breakdown; [GitHub milestones and blockers](docs/planning/github-work.md).
- [Design references](references/README.md) — design input, subordinate to the specifications and ADRs.
- [Open evidence register](docs/specifications/open-evidence.md) — unresolved decisions and required proof-of-concept evidence.

## License

Coconsole is licensed under either the [MIT License](LICENSE-MIT) or the
[Apache License, Version 2.0](LICENSE-APACHE), at your option.

Unless you explicitly state otherwise, contributions intentionally submitted
for inclusion in Coconsole are offered under both licenses on the same terms.
Existing third-party licensing and notices are not changed.
