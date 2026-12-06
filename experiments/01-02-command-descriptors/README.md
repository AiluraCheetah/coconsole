# 01.02: Command descriptor representation

Evidence for [#24](https://github.com/ailuracollective/coconsole/issues/24).
This unpublished Cargo fixture does not select Coconsole's API or change the
root workspace. Use the repository's pinned Rust 1.100.1 toolchain:

```sh
cd experiments/01-02-command-descriptors
cargo fmt --all -- --check
cargo test --locked --workspace -- --nocapture
cargo clippy --locked --workspace --all-targets -- -D warnings
```

Two representations bind the same declaration and invoker against identical root
and grouped input. The static overlay stores a reference to immutable declared
metadata and borrows the default name; a configuration-owned override moves in
the existing String buffer. The owned snapshot materializes String metadata,
moving the same override when available. Both preserve the original callable
function and yield the same root path (`add`), grouped path
(`math increment`), help (`add one`) and result (5). Configuration variables
can go out of scope before descriptors are invoked. The static declaration
retains the actual `'static` metadata lifetime.

On x86_64 Linux, inline fixture sizes were 32 versus 56 bytes. Owned metadata
buffers were 0 versus 2 on root, and 1 versus 2 with an override, excluding
fixtures' rendering, registry allocations and configuration creation. Those
counts describe owned buffers in these implementations, not measured allocator
operations, a speed result, or a portable ABI layout. Verified the static
metadata pointer and moved override pointer. An owned snapshot offers a more
uniform object for mutation and serialization; the overlay avoids eagerly
cloning declaration metadata when only the effective name varies.

A sibling typed invoker resolves `super::Amount` inside the original module.
The 01.01 failure is independently reproduced by moving the same relative
type into a child adapter: rustdoc's negative test emits E0425 only in the
nested adapter's signature. Prefer evaluating a static declaration plus
effective overlay and a generator that keeps typed code at original lexical
depth. This fixture writes the adapter explicitly as a control, does not
implement a macro or public registration API, and does not resolve generated
sibling-name collisions, arbitrary visibility, async adapter types, registry
inheritance, or lifetime issues for non-static declarations. No production
representation is approved.

Observed: two unit tests, one compile-fail fixture, rustfmt, and strict Clippy
passed on Rust 1.100.1 (x86_64 Linux).
