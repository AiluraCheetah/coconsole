# coconsole-core

> [!NOTE]
> Coconsole is under active development; APIs, configuration, and
> documentation are subject to change without notice.

Parser- and runtime-neutral contracts for composing a console
application: typed command and hook declarations, their metadata,
and the outcomes they produce. This crate decides no parsing,
scheduling, rendering, or dependency-resolution behaviour — those
live in the facade (`coconsole`), the DI container
(`coconsole-container`), and the macro generators
(`coconsole-macros`), which build on the types defined here.

## What's inside

| Module | Responsibility |
| --- | --- |
| `application` | Application identity and the root-vs-composed choice |
| `command` | Command declarations and sync/async invokers |
| `capability` | Optional capability classes and availability boundaries |
| `error` | Classified failures and per-platform custom exit codes |
| `lifecycle` | Dispatch phases, hook contracts, invocation context, cancellation, planned execution |
| `metadata` | Command naming, public inputs, and input-collision rules |
| `outcome` | Normalized command outcomes and secondary failures |

The `lifecycle` module is split by responsibility: `hooks` (hook
contracts), `context` (per-invocation state), `cancellation`
(cooperative tokens and waiting), and `planned` (the runtime-owned
prepare/authorize/apply decision). The `metadata` module likewise
splits into `name` (identity and spelling validation), `input`
(public input declarations), and `collision` (collision detection);
its root keeps the schema version and the `CommandMetadata`
aggregate. Every type is also re-exported at its module root.

## Example

Composing an application is a pure value transformation — nothing
runs until a host (the facade) executes it:

```rust
use coconsole_core::{Application, ApplicationComposition};

let application = Application::new("greet").root("greet-command");

assert_eq!(application.identity().name(), "greet");
assert_eq!(
    application.composition(),
    &ApplicationComposition::Root("greet-command")
);
```

## Boundaries

- **No parsing**: metadata here is declaration only; the facade
  projects it onto its parser.
- **No runtime**: no executors, async runtimes, or I/O. Async is
  described by the `AsyncInvoker`/`AsyncHook` contracts and driven
  by the caller's executor.
- **No resolution**: injected services are named by parameter, not
  resolved here; `coconsole-container` owns the registry.
- **No persistence**: configuration loading and storage belong to
  `coconsole-config`, not to these composition contracts.

## Verification

From the repository root, with the pinned toolchain:

```sh
cargo test -p coconsole-core --locked
cargo clippy -p coconsole-core --all-targets --locked -- -D warnings
```

See the [crate boundaries](../../docs/architecture/crate-boundaries.md)
for the allowed dependency graph and the
[normative specifications](../../docs/specifications/README.md) for
the requirements these contracts implement.
