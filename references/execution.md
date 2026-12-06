# Dependency injection and execution

Services exclusively annotated constructor functions, explicitly registered descriptors. #[service] transient, consumed as T; #[singleton] lazy shared instance, consumed as Arc<T>. Arc<dyn Trait> supported in MVP for dyn-compatible traits. No silent cloning or transfer of singleton ownership. Option<T>/Option<Arc<T>> is None only when absent; construction failures propagate. Duplicate registrations rejected; explicit replacements before freeze. Freeze registry before execution. No scoped services initially.

```rust
#[service]
fn builder(config: BuildConfig) -> BuildService { BuildService::new(config) }
#[singleton]
async fn database(config: DatabaseConfig) -> Result<Database> {
    Database::connect(config).await
}
#[command]
async fn migrate(database: Arc<Database>) -> Result<()> { database.migrate().await }
```
Illustrative syntax. Trait binding syntax and Send/Sync/'static requirements pending POC.

Validate declared dependency graph without instantiating services; detect cycles during resolution too, including concurrent waits. One successful singleton instance per application; failures allow later retries; cancelled initialization resets state. Concurrent waiters must not create duplicate successful instances. Define retry/waiter semantics experimentally. OnceCell alone does not solve cycles. RAII governs destruction.

Sync and async execution paths separate. Sync handlers must reject async dependencies transitively; async handlers may use both. Tokio optional, current_thread default, multithread declarative opt-in. No hidden block_on for sync handlers. Existing runtime integration deferred. Blocking constructors can stall current_thread; no automatic offload of all sync constructors. Cooperative cancellation, not guaranteed interruption of blocking code.

Lifecycle target: register, freeze, parse/select, validate, select execution mode, before hooks, resolve handler dependencies, invoke, after hooks, output/finalize, exit. Help/version/introspection fast path must not instantiate business services or start unnecessary runtimes. Exact validation and finalization/output ordering pending.

Hooks are annotated functions with generated adapters; before in registration order, after/finally reverse. Before failure skips handler and finalizes started hooks (including failing hook as illustrated); after observes without changing result. Preserve primary error and report secondary cleanup failures. Panics retain natural Rust behavior; no promise of finally on abrupt termination. Hooks may resolve dependencies lazily. Exact signatures, grouping, after failure and cancellation behavior require tests. Persistent apps own loops; signals/cancellation/lifecycle only.
