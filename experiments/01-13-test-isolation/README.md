# 01.13: Concurrent test-app isolation

Issue [#35](https://github.com/ailuracollective/coconsole/issues/35) ·
[SPEC-24](../../docs/specifications/quality-and-packaging.md#spec-24) ·
[POC-09](../../docs/specifications/open-evidence.md#poc-09).

## Reproduce

From this experiment directory with the repository's pinned Rust toolchain:

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

The first test constructs two typed fixture declarations and synchronizes the
independent application invocations at a barrier. Both execute the same command
behavior: resolve a lazy per-app singleton, read the injected environment and
input, write independent stdout and diagnostics buffers, and write a receipt
into a distinct temp directory. One path is synchronous; the other explicitly
yields once and is polled again only after its waker fired. Repeated resolution
within one application returns the same allocation; across applications both
allocations remain live and differ. A read-only snapshot of the process
environment is unchanged. The negative control shares one container and
observes the other declaration's prefix and pointer identity.

## Evidence and limits

Rust stable 1.100.1, x86_64 Linux: both tests passed. The recommended next
prototype should keep fixture declaration separate from production composition,
inject the IO/environment and file paths, and allocate a new container for each
app. This fixture does not select a production test API, override future service
registrations, exercise actual process-level environment changes, or validate
lifecycle hooks, cancellation races, or a general-purpose async executor.
