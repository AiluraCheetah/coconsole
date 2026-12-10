# Macro infrastructure

The macros provide private helpers for comma-separated attribute metadata,
source-spanned errors, and absolute paths to the consumer's facade alias.
Generated code uses the facade's hidden command ABI without creating a
macros-to-facade Cargo edge.

## Fixture verification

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

The same command exercises the private signature analyzer. It checks the
declared sync/async mode, classification by parameter markers (not type
names), preservation of an aliased return type, and diagnostics for
generics, borrowed injection, unsafe and destructured handlers, conflicting
markers and opaque returns. Signature analysis preserves explicit types for
Rust to resolve; it does not infer compatibility from their spelling.

## Command declaration

The macros generate the core declaration and typed sync/async invoker
without moving type tokens into a child module. The fixture supplies
canonical core metadata as a const expression, tests both invokers against
direct calls with `super::` types and a renamed facade, and verifies that a
duplicate sibling name fails to compile. The caller of the generator supplies
the metadata and sibling name; public naming and registration are outside
the generator's scope.

The `#[command]` macro exposes the selector value alongside the original
handler:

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
The macro accepts bare `#[command]` on lowercase snake-case functions and
supports typed owned parameters without registering or resolving services.
The macro does not accept attribute arguments or custom naming, and parser
integration, registration, and result normalization are outside its scope.
The fixture tests alias and re-export behavior as well as disabled and
private command paths. Macro dependencies execute on the build host, not in
the runtime binary; the development toolchain does not establish the
consumer MSRV.

## Positional arguments

Bare `#[arg]` is accepted on required positional parameters. The generated
bridge parses each annotated type using Rust's `FromStr`, in declaration
order. The same list feeds canonical public metadata; unannotated injected
parameters are not included. The function remains callable directly. The
isolated fixture uses the generated bridge and metadata to verify usage
text, typed values, and usage failures before the handler is called. The
generated bridge is not the production Clap adapter. Optional positional
inputs, repeating positional inputs, default values, and custom constraints
are not supported.

## Flags

The macros support typed named options and explicit short spellings:

- `#[flag(short = 'j')]` on `jobs: u16` accepts `--jobs 4` or `-j 4`.
- `#[flag]` on `release: bool` accepts `--release` without a value; omission
  gives `false`. A short spelling is never inferred.

Long names come from lowercase parameter names, with underscores mapped to
hyphens. Non-switch options take one value parsed by `FromStr`: `Option<T>`
binds `None` when omitted, and `#[flag(default = ...)]` supplies the value
when omitted (an explicit value wins). `#[flag(conflicts = [...])]` and
`#[flag(requires = [...])]` project option relations into metadata and are
validated before binding. Switch recognition covers primitive `bool`
syntax, not type aliases. The parser fixture resolves spellings from
canonical metadata and exercises the typed bridge; counts and negation are
not supported.

Repeatable value flags collect every occurrence in invocation order:
`Vec<T>` collects every occurrence of the flag (an absent flag binds an
empty collection), `Option<Vec<T>>` binds `None` when absent, and a declared
default seeds a one-element collection that explicit occurrences replace
entirely. Metadata carries the repeatable cardinality and help renders it
as specified in the
[normative commands specification](../../docs/specifications/commands.md).

## Argument groups

Explicit groups consist of named fields:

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
