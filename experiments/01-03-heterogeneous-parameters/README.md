# 01.03: Heterogeneous parameter adapters

Evidence for [#25](https://github.com/ailuracollective/coconsole/issues/25).
The isolated working macro is experimental, not a dependency of, or a
public API in, the production workspace. Reproduce with Rust 1.100.1:

```sh
cd experiments/01-03-heterogeneous-parameters
cargo fmt --all -- --check
cargo test --locked --workspace -- --nocapture
cargo clippy --locked --workspace --all-targets -- -D warnings
```

| Declaration | Extraction | Observed behavior |
| --- | --- | --- |
| `#[arg] label: String`, `#[arg] count: u16` | Typed positional conversion, independently of service/flag positions | `"cost"`, `4`; invalid count reports positional index 1 |
| `#[flag] repeat: bool` | Typed named conversion | `true` enables multiplication |
| `#[args] output: Output` | Group trait supplies typed fields via named inputs | Colon and suffix produce `cost:12!`; missing suffix reports the group field |
| `scale: Scaling` | Owned service from type-directed resolver | Factor 3 produces 12, even if a CLI field named scale exists; no resolver value reports service failure |
| Generic or borrowed dependency | Macro rejects signature shape at the source token | Compile-fail diagnostics point to the generics and reference type respectively |

Run the direct original and generated sibling with equivalent inputs. The
generated path also agrees with a private handwritten adapter used as a control
for success, invalid input and missing service. Explicit role attributes avoid
inferring input vs service from an item's type name and do not introduce a
universal argument-bag API. The private handwritten control omits codegen and
is simple to trace but duplicates each role/order mapping and can drift if a
declaration changes. The macro retains Rust type checking and original calls,
but needs deliberate collision handling and good diagnostics.

Recommend testing role-aware generation further. `ReadGroup` is implemented by
the test fixture, not generated; its format is not a selection. This POC uses
a private input fixture rather than Clap; arbitrary attributes, async,
arbitrary contexts and crate re-exports, nested borrowed types, output
normalization, and production service resolution are not tested. The sibling
adapter reserves a synthetic name and is not a stable scheme.

Observed: four unit tests across packages, two compile-fail fixtures, rustfmt,
and strict Clippy passed on Rust 1.100.1 (x86_64 Linux). The macro fixtures
compile against locked syn 2.0.119.
