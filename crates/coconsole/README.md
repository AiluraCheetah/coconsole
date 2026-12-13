# coconsole

> [!NOTE]
> Coconsole is under active development; APIs, configuration, and
> documentation are subject to change without notice.

The public declarative facade for console applications: commands,
services, and hooks are declared with attributes, and this crate
composes, parses, and executes them. Dependency resolution lives in
`coconsole-container`, contract types in `coconsole-core`, and code
generation in `coconsole-macros`; the facade wires them together
behind the declarative surface — there is no parallel manual API.

## Requirements

Stable Rust 1.91 or newer (the declared MSRV, proven by CI).

## What's inside

| Module | Responsibility |
| --- | --- |
| `application` | Composition (`Application`, `RootApplication`, `CommandApplication`) and process entry points |
| `commands` | Command registration, the validated `CommandSet`, and generated descriptors |
| `dispatch` | Leaf invocation: phase ordering, hooks, cancellation gates (sync and async) |
| `execution` | Parse-result folding and root/tree execution (sync, caller-polled async, optional Tokio) |
| `parser` | Projection of declared inputs onto Clap and invocation normalization |
| `console` | Injectable streams, styling, terminal capabilities, diagnostics |
| `output` | The single output pipeline: rendering, machine mode ironing, secondary reporting |
| `input` | Secret handling, signals bridge, flag rules |
| `hooks` | Lifecycle hook registration (`Hooks`, `HookSet`) |

Macros are re-exported from `coconsole-macros` (`command`, `service`,
`singleton`, `before`/`after`/`finally`, `cli`, `app!`, `Args`, …);
generated code reaches contracts through the hidden
`coconsole::__internal` surface, which is not a public API.

## Example

```rust
use coconsole::{Application, command};

#[command]
fn greet() -> String {
    "hi".to_string()
}

let root = Application::new("greet").root(greet::COMMAND).unwrap();
assert_eq!(root.name(), "greet");
```

For a complete runnable application — composed subcommands, a
JSON machine output, and an error path with its exit code — see
`examples/getting_started.rs`, built only on the public API (CI
builds it under the `json` feature so it cannot rot):

```sh
cargo run -p coconsole --features json --example getting_started -- greet world
cargo run -p coconsole --features json --example getting_started -- --json status
cargo run -p coconsole --features json --example getting_started -- task add ""
```

Copy it into your own crate with the dependency form in
`## Consumption` below, enabling the facade `json` feature plus
`serde` with its `derive` feature, as shown in the example header.

## Registering commands from a parent module

With one module per command, keep the handler in its own module and
re-export its generated descriptor there, then register the re-export
from the parent module that composes the application:

```rust
// src/commands/info.rs
use coconsole::{Args, command};

#[derive(Args)]
struct InfoFlags {
    #[flag(help = "show details")]
    verbose: bool,
}

pub use self::info::COMMAND;

#[command]
fn info(#[args] flags: InfoFlags) -> String {
    if flags.verbose { "info: on".to_owned() } else { "info: off".to_owned() }
}
```

```rust
// src/commands/mod.rs
pub mod info;

use coconsole::{CommandSet, Commands, RegistrationError};

pub fn compose() -> Result<CommandSet, RegistrationError> {
    Commands::compose(|commands| commands.register(info::COMMAND))
}
```

The handler and its flag/output types keep their natural visibility —
typically private to the command module. Generated items follow the
handler's visibility, so registering from the parent module does not
require widening those types (for example to `pub(crate)`).

## Features

The default feature set is empty (text-only, no Tokio):

| Feature | Effect |
| --- | --- |
| `json` | Machine rendering and the reserved `--json` global flag (serde-backed) |
| `tokio` | `run_tokio` current-thread runtime entry points |
| `tokio-multithread` | Opt-in multi-thread Tokio flavor (implies `tokio`) |
| `signals` | Translates supported process signals into cancellation-token requests |
| `color` | Styled help and parse errors on terminals (clap `color`) |

## Consumption

The workspace crates are not published yet (`publish = false`,
version `0.0.0`). Public crates.io distribution with coordinated
versions is the recorded target (SPEC-26), but it is not in effect
today and no date is promised. Until a first published release
lands, the intended external consumption path is a git dependency
pinned to a full commit SHA:

```toml
coconsole = { git = "https://github.com/ailuracollective/coconsole", rev = "<full-commit-sha>" }
```

Pin the full SHA, not a branch, and move it deliberately: there is
no semver signal yet, and pre-1.0 APIs may change without notice.

## Boundaries

- **Declarative only**: handlers and services are annotated
  functions; registration goes through the generated companions
  (`Commands::compose`, `Hooks::compose` closures receive them).
- **Sync/async separated**: sync execution never requires a runtime
  and rejects async handlers/dependencies; async execution is
  caller-polled unless the Tokio feature is enabled.
- **Tokio optional**: builds without the `tokio` feature resolve no
  Tokio dependency.
- **Flat `Args` only**: `#[derive(Args)]` fields are leaf
  `#[arg]`/`#[flag]` fields. Nested or flattened `Args` groups are
  rejected at compile time ("nested Args groups are not supported;
  use #[arg] or #[flag] on a leaf field"; SPEC-06), so positional
  `Args` fields stay local to each command. Shared flags have their
  own single-declaration path: a flag-only `Args` group registered
  once with `#[cli(globals = FlagGroup)]` and opted into per command
  with `#[globals]` (SPEC-07). No nested-group flattening is
  promised; adding it would require a specification amendment first.
- **No configuration loading (yet)**: the facade loads no
  configuration, and `coconsole-config` is currently a scaffold
  with no loading API (its planned boundary is SPEC-18–SPEC-20,
  Stage 07). Until that lands, applications load their own
  configuration behind a typed boundary of their own.

## Verification

From the repository root, with the pinned toolchain:

```sh
cargo test -p coconsole --locked
cargo check -p coconsole --no-default-features --locked
cargo clippy -p coconsole --all-targets --locked -- -D warnings
```

See the [crate boundaries](../../docs/architecture/crate-boundaries.md)
for the allowed dependency graph and the
[normative specifications](../../docs/specifications/README.md) for
the requirements this facade implements.
