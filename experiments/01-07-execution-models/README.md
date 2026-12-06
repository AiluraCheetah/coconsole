# 01.07: Separate sync and async execution

[Coconsole #29](https://github.com/ailuracollective/coconsole/issues/29) |
[POC-03](../../docs/specifications/open-evidence.md#poc-03) |
[Tokio Builder](https://docs.rs/tokio/1.54.1/tokio/runtime/struct.Builder.html) |
[Tokio spawn_blocking](https://docs.rs/tokio/1.54.1/tokio/task/fn.spawn_blocking.html)

This isolated crate probes executable behavior, not a supported runtime ABI or
production dependency change.

```sh
cd experiments/01-07-execution-models
cargo +1.100.1 tree --locked --no-default-features
cargo +1.100.1 test --locked --no-default-features
cargo +1.100.1 test --locked --features async-execution
cargo +1.100.1 test --locked --all-features
cargo +1.100.1 run --quiet --locked --no-default-features -- sync
cargo +1.100.1 run --quiet --locked --features async-execution -- async
cargo +1.100.1 run --quiet --locked --features multithread -- multi
```

Linux/Rust 1.100.1 reference run: 2 / 3 / 3 passing tests in the no-default,
async/current-thread, and all-feature builds. The no-default dependency tree
consisted of the fixture package alone (no Tokio). Trace output, in order:

```text
sync (ordinary function call)
Tokio current_thread
Tokio multi_thread
```

With no features, a request for async explicitly failed. In an async-enabled
build without the multithread feature, opt-in failed rather than silently
choosing a different runtime. In the full build, current-thread remained the
default; the multi trace required both the feature and the request. Graph
validation traversed two sync nodes and flagged the async grandchild before
invoking anything. Cancellation was observed through an explicitly awaited
one-shot signal and the cooperative task returned its cleanup trace. In the
control case a spawned blocking closure signalled that it had started; abort
did not complete its handle during the bounded probe, and only its own release
let it finish.

A single implicit async adapter or hidden block_on would obscure whether a
normal sync application depends on Tokio and would hide this transitive
invalid edge. Keep entry selection explicit and reject incompatible dependencies
before construction. No conclusions about event-loop reuse, executor
integration, OS termination, portability, or production handler ABI are implied.
