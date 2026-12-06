# Macro infrastructure

Stage 03.01 provides private helpers for comma-separated attribute metadata,
source-spanned errors, and absolute paths to the consumer's facade alias.
Only the temporary downstream probe emits tokens here. It uses the real
facade's hidden command ABI without creating a macros-to-facade Cargo edge.
There is no public command attribute or registration API yet.

From the repository root, with the pinned toolchain and Python 3:

```sh
cargo fetch --locked
cargo fmt --all -- --check
cargo test --workspace --locked
python3 crates/coconsole-macros/tests/run-fixtures.py
python3 scripts/check_architecture.py
```

The fixture command builds and runs the same consumer with the canonical
Cargo dependency and with `renamed`, both with same-named local modules.
It then expects an unsupported option to fail compilation and checks that the
primary diagnostic spans only that option in the caller. The temporary builds
run offline and leave the workspace lockfile unchanged.

The same command exercises the private Stage 03.04 signature analyzer. It
checks the declared sync/async mode, classification by parameter markers (not
type names), preservation of an aliased return type, and diagnostics for
generics, borrowed injection, unsafe and destructured handlers, conflicting
markers and opaque returns. Signature analysis preserves explicit types for
Rust to resolve; it does not infer compatibility from their spelling.

Stage 03.03 generates the core declaration and typed sync/async invoker
without moving type tokens into a child module. The fixture supplies
canonical core metadata as a const expression, tests both invokers against
direct calls with `super::` types and a renamed facade, and verifies that a
duplicate sibling name fails to compile. The caller of the generator supplies
the metadata and sibling name; neither public naming nor registration is
specified by this probe.

Command semantics, the public attribute, conditional declarations, macro
re-exports and result normalization are deferred. The probes do not promise a specific
attribute grammar, support for multiple facade aliases, or a consumer MSRV.
The macro dependencies execute on the build host, not in the runtime binary.
