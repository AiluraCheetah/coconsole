# coconsole-container

> [!NOTE]
> Coconsole is under active development; APIs, configuration, and
> documentation are subject to change without notice.

Parser-neutral dependency-injection registry: generated service
descriptors are recorded without constructing anything, frozen into
an immutable registry, and resolved through typed and erased
invokers. The declared dependency graph is validated before any
construction — missing, mistyped, or ownership-mismatched
dependencies, sync-to-async chains, and cycles are errors with
deterministic paths.

## What's inside

| Module | Responsibility |
| --- | --- |
| `registry` | Composition (`Services`), freeze, explicit replacement, graph validation entry points |
| `registry::graph` | Declared-graph projection, cycle and sync/async validation with deterministic paths |
| `descriptor` | Constructor modes, lifetimes, and service descriptors |
| `identity` | Typed service identities |
| `request` | Dependency requests and ownership |
| `invocation` | Typed/erased sync and async invoker contracts and error channels |
| `binding` | Generated trait bindings and constructor-failure capture |
| `erased_error` | Erased error payloads preserving sources where supported |
| `registry::singleton_slot` | Lazy singleton slots: lease, handoff, waiter wakeup |
| `registry::wait_edges` | Wait-for graph coordination and cross-task cycle detection |

## Example

```rust
use coconsole_container::{
    ConstructorMode, ServiceDescriptor, ServiceIdentity, ServiceLifetime, Services,
};

struct Answer(u32);

fn build_answer() -> Answer {
    Answer(42)
}

const ANSWER_ID: ServiceIdentity<Answer> = ServiceIdentity::new("answer");

let mut services = Services::new();
services
    .register(ServiceDescriptor::generated(
        ANSWER_ID,
        ServiceLifetime::Transient,
        ConstructorMode::Sync,
        &[],
        build_answer as fn() -> Answer,
    ))
    .unwrap();

let registry = services.freeze();
assert_eq!(
    registry
        .resolve_transient::<Answer, fn() -> Answer>(ANSWER_ID)
        .unwrap()
        .0,
    42
);
```

## Boundaries

- **Generated declarations only**: `register` rejects handwritten
  descriptors; services are declared by the `#[service]` /
  `#[singleton]` macros in the facade.
- **Freeze seals the registry**: duplicate keys are rejected at
  composition, explicit replacement is atomic before freeze, and a
  frozen registry cannot be mutated or re-registered into.
- **No construction during validation**: graph validation and
  `validate_sync_handler` inspect declarations only.
- **No parsing or execution**: CLI concerns belong to the facade;
  this crate only resolves services.

## Verification

From the repository root, with the pinned toolchain:

```sh
cargo test -p coconsole-container --locked
cargo clippy -p coconsole-container --all-targets --locked -- -D warnings
```

See the [crate boundaries](../../docs/architecture/crate-boundaries.md)
for the allowed dependency graph and the
[normative specifications](../../docs/specifications/README.md) for
the requirements this registry implements.
