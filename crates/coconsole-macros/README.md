# Macro infrastructure

Stage 03.01 provides private helpers for comma-separated attribute metadata,
source-spanned errors, and absolute paths to the consumer's facade alias.
Generated code uses the facade's hidden command ABI without creating a
macros-to-facade Cargo edge.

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

Stage 03.02 exposes the selector value alongside the original handler:

```rust
use coconsole::command;

#[command]
fn show_status() -> String {
    String::from("ready")
}

assert_eq!(show_status(), "ready");
let _declaration = show_status::COMMAND;
```

Both surfaces share the handler's visibility and conditional compilation.
The current slice accepts bare `#[command]` on lowercase snake-case functions
and supports typed owned parameters without registering or resolving services.
Attribute arguments, custom naming, parser integration,
registration and result normalization are deferred. The fixture tests alias
and re-export behavior as well as disabled and private command paths. Macro
dependencies execute on the build host, not in the runtime binary; the
development toolchain does not establish the consumer MSRV.


Stage 03.05 accepts bare `#[arg]` on required positional parameters. The
generated bridge parses each annotated type using Rust's `FromStr`, in
declaration order. The same list feeds canonical public metadata; unannotated
injected parameters are not included. The function remains callable directly.
The isolated fixture uses the generated bridge and metadata to verify usage
text, typed values, and usage failures before the handler is called. It is not
the production Clap adapter. Optional/repeating inputs, default values, and
custom constraints are deferred.


Stage 03.06 supports typed named options and explicit short spellings:

- `#[flag(short = 'j')]` on `jobs: u16` accepts `--jobs 4` or `-j 4`.
- `#[flag]` on `release: bool` accepts `--release` without a value; omission
  gives `false`. A short spelling is never inferred.

Long names come from lowercase parameter names, with underscores mapped to
hyphens. Non-switch options take one value parsed by `FromStr`: `Option<T>`
binds `None` when omitted, and `#[flag(default = ...)]` supplies the value
when omitted (an explicit value wins). `#[flag(conflicts = [...])]` and
`#[flag(requires = [...])]` project option relations into metadata and are
validated before binding. This slice recognizes primitive `bool` syntax for
switches, not type aliases. The parser fixture resolves spellings from
canonical metadata and exercises the typed bridge; counts and negation are
deferred (Stage 03.21).

Stage 03.20 adds repeatable value flags: `Vec<T>` collects every occurrence
of the flag in invocation order (an absent flag binds an empty collection),
`Option<Vec<T>>` binds `None` when absent, and a declared default seeds a
one-element collection that explicit occurrences replace entirely. Metadata
carries the repeatable cardinality and help renders it the way the
specification describes; see the normative text in
`docs/specifications/commands.md`.

Stage 03.07 supports explicit groups made of named fields:

```rust
use coconsole::{Args, command};

#[derive(Args)]
struct BuildOptions {
    #[arg]
    source: String,
    #[flag(short = 'j')]
    jobs: u16,
}

#[command]
fn build(#[args] options: BuildOptions) -> String {
    format!("{}:{}", options.source, options.jobs)
}
```

Grouped fields use the same metadata and typed conversion as direct
parameters, in declaration order. The group name adds no CLI prefix; members
share the command's CLI scope and collisions are diagnosed during compilation.
Unannotated handler parameters remain injected. Every group field must have
`#[arg]` or `#[flag]`; tuple, generic, implicit and nested groups are not
supported. The isolated fixtures exercise binding and rejection without
introducing the production parser.
