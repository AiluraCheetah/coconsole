# 01.05: DI ownership and trait binding

[Coconsole #27](https://github.com/ailuracollective/coconsole/issues/27) |
[POC-02](../../docs/specifications/open-evidence.md#poc-02)

This isolated crate is a test harness, not a component API or a new workspace
member. With the repository's Rust 1.100.1:

```sh
cd experiments/01-05-di-ownership
cargo +1.100.1 test --locked
```

Linux reference run: three passing unit tests and three passing compile-fail
doctests (non-thread-safe erased object, borrowed value in the `Any` slot, and
registration after freeze).

| Probe | Observed |
| --- | --- |
| Owned transient with no `Clone` | Two resolutions returned independent values in construction order. |
| Shared concrete and dyn-compatible trait keys | Both bindings started uninitialized and produced pointer-identical handles after coercion to the same trait object. The service itself does not implement `Clone`. |
| Optional dependency | Missing key returns `None`; registered construction error propagates. |
| Registration | Duplicate registration errors; replacement requires an existing typed key; freeze consumes the builder. |
| Bounds | Local transient returned an `Rc` without `Send`. An `Arc<dyn Trait + Send + Sync>` rejects an `Rc`-holding payload; an `Any` slot rejects a borrowed value. |

For a binding prototype, keep local ownership and thread-safety independent.
The fixture registers concrete and trait keys against one lazy allocation.
Per-key initialization would be simpler if identity across keys were irrelevant,
but would not satisfy this fixture's alias-identity requirement. A static
associated-type binding could avoid dynamic erasure, at the cost of encoding
bindings in the registry type rather than the fixture's frozen table.
These are design comparisons, not approved syntax. `Any` currently supplies
the fixture's `'static` bound; do not project it onto all future representations.
This registry is deliberately local and does not test concurrent initialization,
upcasting one trait object to another, or async/command integration.
