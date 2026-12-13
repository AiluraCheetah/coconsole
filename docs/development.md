# Development

## Toolchain

Install [rustup](https://rust-lang.org/tools/install/), then open a new terminal
in the repository. The committed [toolchain file](../rust-toolchain.toml)
pins a stable **development** version and requests rustfmt and Clippy. Let
rustup select it automatically in this checkout, or install it explicitly:

```sh
rustup toolchain install --profile minimal --component rustfmt --component clippy  # installs the pinned version from rust-toolchain.toml
rustc --version
cargo --version
cargo fmt --version
cargo clippy --version
```

- Linux: provide your distribution's native linker and standard C toolchain
  (for example, GCC and binutils on a GNU target).
- Windows: use the Rust MSVC host toolchain and install Visual Studio Build
  Tools with Desktop development with C++ and a Windows SDK.
- macOS: install the Xcode Command Line Tools with `xcode-select --install`.

The consumer MSRV is 1.91. Every workspace crate declares it via
`rust-version.workspace`, and the MSRV CI job proves it by checking
all features and running the library-target tests with Rust 1.91.
The floor sits above Rust 2024's 1.85 language minimum because
current needs use let-chains (stable since 1.88) and
`const TypeId::of` (stable since 1.91) in the container. The pinned
development toolchain above is newer on purpose: a toolchain update
should rerun local and hosted checks, but it does not by itself
change the MSRV. Lowering the MSRV requires removing the
post-1.85 language uses first and re-proving the older toolchain
in CI.

## Git hooks

`tools/internal-tools` is an independent development package,
excluded from the application workspace. On a fresh clone, install the hooks
via `husky-rs` and run their tests with:

```sh
cargo test --locked --manifest-path tools/internal-tools/Cargo.toml
```

The pre-commit hook checks only staged Rust file contents, without rewriting
or staging files. It also fails staged Markdown that `rumdl fmt --check`
would change, using [.rumdl.toml](../.rumdl.toml) (which excludes
`.github/`, `.ailura/`, and `.agents/skills/`); the Markdown check is
skipped with a warning when neither `rumdl` nor `uvx` is installed. The
Rust check and the commit-msg hook use the tools crate manifest directly,
and the commit-msg hook uses `commitlint-rs` and `.commitlintrc.yml`.

## Orca worktrees

[`orca.yaml`](../orca.yaml) defines the setup hook Orca runs when it creates a
worktree from this repository: it initializes the CodeGraph index for the new
checkout and prefetches locked Cargo dependencies. Orca asks for approval
before running a repo setup hook whose content changed; pass `--setup skip`
when creating a worktree to bypass it. The archive hook only logs the branch
and uncommitted state before removal and always succeeds, so it never blocks
deletion; removing the worktree itself discards its `.codegraph/` and
`target/` directories. Both hooks are inert outside Orca.

## Workspace verification

Run these commands from the workspace root. They use the checkout's
selected toolchain and work from Bash or PowerShell; no shared environment
edits or secrets are needed.

```sh
cargo metadata --no-deps --format-version 1
cargo fmt --all -- --check
cargo check --workspace --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

A nonzero status is a failure; read the diagnostic before changing code or
settings. See [crate boundaries](architecture/crate-boundaries.md) for separate
minimal/default feature and dependency audits. See [quality checks](quality.md)
for the architecture guard and lint policy.

The workspace implements the declarative framework:

- `coconsole` facade: commands, Clap parser adapter, execution, DI
  integration, lifecycle hooks, text output.
- `coconsole-core`: contracts.
- `coconsole-container`: dependency injection.
- `coconsole-macros`: procedural macros (`#[command]`, `#[service]`,
  `#[singleton]`, hook attributes).

The facade's default `json` marker is disableable and does not by itself
serialize output. The `coconsole-cli` developer binary reports that
developer tooling is unavailable and exits with failure; declarative
commands are exercised through the library API and the test suite.

## References

- [POC-11](specifications/open-evidence.md#poc-11) — measured
  feature/platform matrix; consumer MSRV declared (1.91, issue #66).
