# Dependencies and ownership

Source: [ADR-08–ADR-12](../../references/decisions.md#dependency-injection).
See the [traceability index](README.md#adr-coverage) and
[POC-02](open-evidence.md#poc-02) for storage, ownership and concurrency evidence.

### SPEC-08

**Service declarations.** Public services MUST be annotated constructor
functions with generated descriptors and explicit composition. Do not support
public manual factories or struct-field injection in the initial API.

### SPEC-09

**Lifetime and ownership.** Initially support only transient and singleton
services. Instantiate lazily. Consume a transient as owned `T` and a singleton
as shared `Arc<T>`. MVP MUST support shared `Arc<dyn Trait>` for dyn-compatible
traits. Do not silently clone a singleton into an owned value or transfer
ownership of the singleton instance. Scoped services and a universal `Arc`
requirement are not part of the initial contract.

Declare a shared view with `#[singleton(bind(reader = dyn Reader))]` on a
synchronous, parameterless constructor. Register its generated `SERVICE` in
the existing service composition; it publishes both the original service key
and the named trait key together. After freeze,
`registry.resolve_singleton_trait::<dyn Reader>("reader")` returns the same
allocation as a concrete resolution. The caller does not name the concrete
type or its constructor. Add `Send + Sync` to the declared trait object only
when the consumer requires it. Trait bindings neither accept user callbacks
nor keep a second instance cache.

### Supported shared (`Arc`) spellings

A dependency is classified as shared only when its type is `std::sync::Arc<T>`
or `alloc::sync::Arc<T>` (fully qualified), `sync::Arc<T>` (with
`use std::sync;`), or a bare `Arc<T>` (with `use std::sync::Arc;`). `Option<...>`
wraps any of these for optional shared dependencies. Shorter spellings are
verified at compile time against `::std::sync::Arc<T>`, so a shadowed or local
`Arc` is diagnosed instead of silently recorded as shared. `core::sync::Arc`
is not a supported spelling. No additional declaration syntax or alias
resolver is provided; other spellings are unsupported.

### SPEC-10

**Validation and optionality.** Validate declarations at compile time where
possible, validate the declared dependency graph before execution without
instantiating services, and validate actual resolutions at runtime. Missing a
required dependency is an error. Optional resolution returns `None` only when
the dependency is absent; if registered and its constructor fails, propagate the
failure. This distinction also applies to optional shared services. Graph
checks MUST NOT construct a service just to verify presence.

The optional trait lookup follows the same rule as concrete lookups: only an
unregistered key returns `None`. A wrong kind or type at a registered key is
an error, as is a failed constructor.

### SPEC-11

**Registration freeze.** Reject duplicate registrations by default. Permit
explicit replacement only before freezing the registry. Execution MUST NOT
start against a mutable registry. Replacement names the concrete service
key: a generated trait-binding key is a view onto that service, not a
replacement target, and is rejected. The candidate's keys are validated
before the registry changes, so a rejected replacement leaves the original
registration unchanged.

### SPEC-12

**Singleton concurrency and recovery.** Share a single successfully initialized
instance per application. Concurrent requests MUST NOT publish more than one
successful instance. Failure or cancellation during initialization MUST allow a
later attempt; it is not a permanent cached failure. Detect cycles in declared
dependencies and in actual resolution, including cross-task waits. A concurrent
cycle MUST NOT leave waiters deadlocked. Exact synchronization, waiter outcomes
and retry scheduling are open; see [POC-02](open-evidence.md#poc-02).

### Handler injection

A synchronous handler declares an injected dependency as an unannotated
parameter; no `Inject<T>` wrapper, argument bag, or service discovery is
introduced, and command, CLI-argument, and global metadata declarations are
unchanged. The parameter name is the service identity (the binding key for a
trait view). Classification follows the dependency spellings above: owned `T`
resolves a transient, `Arc<T>` resolves the shared singleton, `Arc<dyn Trait>`
resolves the named trait binding to the same allocation, and `Option<...>`
wraps any of these with absence-only `None` semantics.

The application supplies one frozen registry through
`Application::services(...)`. The generated sync adapter resolves only the
selected handler's parameters, lazily, after CLI inputs and the global group
bind and before the handler runs, so resolution and constructor failures are
errors before handler effects. Help, version, and parsing or input-binding
errors construct nothing; an `InvalidUsage` error returned by the handler
after construction is not covered by that guarantee. Without a supplied
registry a required parameter fails with a
general error and an optional parameter resolves to `None`. A synchronous
handler MUST NOT receive an asynchronous service: the declared graph reachable
from its injected parameters, direct and transitive alike, is validated before
any service in the invocation is constructed, and a reachable async service
rejects the invocation naming the handler and the dependency path; erased
resolution reports the mode mismatch, and asynchronous handlers have no sync
adapter; they run only through the caller-polled async path, whose generated adapter resolves
the same parameters through the asynchronous resolution paths. Service
constructors that themselves declare
dependencies resolve through the same erased path, so transitive dependencies
construct lazily in declared order. A resolution failure surfaces as a general
command error whose message is unchanged and whose source chain preserves the
failing constructor's error (and its own sources) when the declared error
converts into `Box<dyn Error + Send + Sync>` (including supported string and
boxed-error types). Other error types, including `Error` implementations that
are not `Send + Sync`, keep the message-only fallback documented on the erased
container error.

### Resolution diagnostics

Every registration, graph, and resolution failure is attributable without
inspecting erased keys: messages name the service key and, where a dependency
is at fault, both the requesting service and the dependency. The rendered
contract is pinned by `crates/coconsole-container/tests/resolution_diagnostics.rs`;
the categories are:

| Failure | Raised by | Attribution |
| --- | --- | --- |
| `NotGenerated`, `Duplicate`, `Missing`, `Binding` | `Services::register` / `replace` | the rejected declaration name |
| `MissingRequired` | graph validation | requesting service and missing dependency |
| `TypeMismatch`, `OwnershipMismatch` | graph validation | requesting service, dependency, and both sides of the mismatch (expected/found type identity, requested ownership/found lifetime) |
| `SyncAsyncIncompatibility` | graph validation | the full chain from the synchronous root — or the affected handler, for handler-reachable async dependencies — to the async target |
| `Cycle` | graph validation | the full declared path around the cycle |
| `Missing`, `TypeMismatch`, `LifetimeMismatch`, `ModeMismatch` | resolution | the requested service name and, for mismatches, the found shape |
| `Graph` | resolution | wraps the validation failure above under an `invalid declared dependency graph:` prefix; nothing is constructed |
| `Dependency` | resolution | the declared dependency whose resolution failed, rendered `dependency '<name>': <failure>` and kept distinct from the requested constructor's own error |
| `Constructor` | resolution | `service constructor failed: <error>` |
| `Cancelled` | resolution | the service whose initialization the waiter gave up on (see async remainder below) |

Causes survive reporting. Typed resolution keeps the concrete constructor
error as the resolution error's `source`, including that error's own source
chain. Erased resolution preserves the original error as its source wherever
the error type converts into `Box<dyn Error + Send + Sync>` (including string
and boxed errors); other payloads keep only their rendered message, as
documented on `ErasedConstructorError`. No service data is formatted into core
errors beyond these names, paths, type identities, and the constructor's own
message. At the executable boundary the facade reuses this policy unchanged:
a resolution failure becomes a general command error whose message is the
rendered resolution failure and whose source is the resolution error itself,
so the whole chain stays inspectable (`missing_service_registry` covers the
separate no-registry case). No separate diagnostics transport exists.

Supported declaration and ownership paths are exactly the ones above:
generated descriptors registered before freeze (manual descriptors are
rejected), explicit replacement of a concrete service key before freeze only
(a generated trait binding is a view, never a replacement target), and typed
or erased resolution against the frozen registry, which share semantics and
the singleton cache. Optional means absence-only `None` (SPEC-10).

Asynchronous constructors cannot be resolved synchronously — a synchronous
chain reaching one is rejected at validation with its path, and resolving an
async-mode service through the synchronous API directly reports the mode
mismatch. The asynchronous resolution paths accept either mode (an async
caller may consume sync dependencies inline) and add no blocking wait
for async singleton coordination — waiters park on wakers in the same coordinated
slots, with the same cross-task cycle detection. Dropping a waiting future
cancels only that waiter; dropping the constructing future releases the
attempt's lease and wakes waiters, so a later resolution retries.
Cooperative cancellation reported by a constructor as its own error, and an
attempt interrupted by a panic, likewise release the attempt's lease on
either path (SPEC-12).
