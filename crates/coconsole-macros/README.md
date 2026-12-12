# coconsole-macros

> [!NOTE]
> Coconsole is under active development; APIs, configuration, and
> documentation are subject to change without notice.

Procedural macros behind the declarative facade: `#[command]`,
`#[service]`, `#[singleton]`, lifecycle hooks, argument groups,
composition, and service registration. Consumers normally use the
re-exports from the `coconsole` facade (`coconsole::command`, …);
generated code reaches contracts through the facade's hidden
`__internal` surface using whatever alias the consumer declared, so
this crate needs no dependency edge back to the facade.

## What's inside

| Area | Contents |
| --- | --- |
| `command` | `#[command]` handlers, options, registration, activation |
| `service` | `#[service]`/`#[singleton]` constructors, invokers, generated descriptors |
| `dependency` | Shared dependency-resolution generation for services, hooks, and commands |
| `inputs` | Argument/flag collection, binding, spelling and metadata generation |
| `hook` | `#[before]`/`#[after]`/`#[finally]` adapters |
| `composition` | `#[services]`/`#[commands]`/`#[hooks]` modules, `app!`, `compose_services`, `compose_hooks` |
| `cli` | `#[cli]` application declaration (`#[console]` is a migration diagnostic only) |
| `output_derive` | `#[derive(CommandOutput)]` with its `#[coconsole(...)]` helper attribute |
| `signature`, `type_check`, `support`, `companion`, `descriptor` | Parameter classification, explicit-type validation, facade-path resolution, shared generation helpers |

Analysis and generation stay separate: classification produces a
`Dep` intermediate representation, and only the generation modules
render tokens from it. Diagnostics are `syn::Error` at the user's
span; macro dependencies execute on the build host, never in the
runtime binary, and the development toolchain does not establish the
consumer MSRV.

## Example

```rust
use coconsole::{Args, command};

#[derive(Args)]
struct BuildOptions {
    #[arg]
    source: String,
    #[flag(short = 'j')]
    jobs: u16,
}

#[command]
fn build(#[args] options: BuildOptions) -> String {
    format!("{}:{}", options.source, options.jobs)
}
```

## Boundaries

- **No runtime code**: expansions reference only the consumer's
  facade alias and `std`/`core`; this crate's own dependencies
  (`syn`, `quote`, `proc-macro2`) are build-host only.
- **No manual API**: handwritten descriptors are rejected by the
  generated registration paths; declarations come from attributes.
- **Diagnostics are contracts**: pass/fail fixture expectations
  (trybuild snapshots in `tests/ui.rs`, per-feature specials in
  `run-fixtures.py`) pin messages and spans; changing either is a
  reviewed change, never a snapshot re-bless by routine.

## Verification

From the repository root, with the pinned toolchain and Python 3:

```sh
cargo test -p coconsole-macros --locked
python3 crates/coconsole-macros/tests/run-fixtures.py
python3 scripts/check_architecture.py
```

See the [crate boundaries](../../docs/architecture/crate-boundaries.md)
for the allowed dependency graph and the
[normative specifications](../../docs/specifications/README.md) for
the requirements these macros implement.
