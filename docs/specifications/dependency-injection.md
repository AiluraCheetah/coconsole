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

### SPEC-10

**Validation and optionality.** Validate declarations at compile time where
possible, validate the declared dependency graph before execution without
instantiating services, and validate actual resolutions at runtime. Missing a
required dependency is an error. Optional resolution returns `None` only when
the dependency is absent; if registered and its constructor fails, propagate the
failure. This distinction also applies to optional shared services. Graph
checks MUST NOT construct a service just to verify presence.

### SPEC-11

**Registration freeze.** Reject duplicate registrations by default. Permit
explicit replacement only before freezing the registry. Execution MUST NOT
start against a mutable registry.

### SPEC-12

**Singleton concurrency and recovery.** Share a single successfully initialized
instance per application. Concurrent requests MUST NOT publish more than one
successful instance. Failure or cancellation during initialization MUST allow a
later attempt; it is not a permanent cached failure. Detect cycles in declared
dependencies and in actual resolution, including cross-task waits. A concurrent
cycle MUST NOT leave waiters deadlocked. Exact synchronization, waiter outcomes
and retry scheduling are open; see [POC-02](open-evidence.md#poc-02).
