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
handler MUST NOT receive an asynchronous service: erased resolution reports
the mode mismatch, and asynchronous handlers have no sync adapter until the
stage 05 execution path exists. Service constructors that themselves declare
dependencies resolve through the same erased path, so transitive dependencies
construct lazily in declared order. A resolution failure surfaces as a general
command error whose message is unchanged and whose source chain preserves the
failing constructor's error (and its own sources) when the declared error
converts into `Box<dyn Error + Send + Sync>` (including supported string and
boxed-error types). Other error types, including `Error` implementations that
are not `Send + Sync`, keep the message-only fallback documented on the erased
container error.
