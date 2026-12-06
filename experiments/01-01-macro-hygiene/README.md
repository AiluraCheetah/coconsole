# 01.01: Procedural macro hygiene

This spike answers [issue #23](https://github.com/ailuracollective/coconsole/issues/23).
It is a separate, unpublished Cargo workspace with its own lockfile. It does
not change the seven production members, their lockfile, features, supported
API, or CI. All annotations and adapter names here are experimental.

## Reproduce

Use the repository's pinned development toolchain via rustup, with rustfmt and
Clippy, and Python 3.10 or newer. From the repository root:

```sh
cd experiments/01-01-macro-hygiene
cargo fetch --locked
cargo fmt --all -- --check
cargo test --workspace --locked
cargo test --workspace --locked --all-features
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
python3 run-ui.py
```

Use `python` where that is the installed executable. To rerun any diagnostic
or control independently, pass its case name from
[the evidence file](evidence.txt), for example:

```sh
python3 run-ui.py --case fixed-canonical --case fixed-renamed --case cargo-aware-renamed
python3 run-ui.py --case relative-path --case collision
```

The diagnostic harness checks compiler JSON for the expected error or message
*and* its primary source line. It runs offline after the initial Cargo fetch
and writes only to a temporary copy of the experiment.

## Findings

| Question | Observed result |
| --- | --- |
| Is the declaration still an ordinary function? | The original synchronous and asynchronous functions produce the same values as their adapters. The public descriptor is a separate value in the companion namespace. The async fixture completes in one poll; it does not claim runtime integration. |
| Does conditional compilation hide both surfaces? | Direct `cfg` works in both attribute orders, and the tested `cfg_attr` works with its feature on and off. Referencing a disabled companion fails at the caller; the disabled original's unresolved type produces no diagnostic. |
| Do re-exports and visibility work? | Tested both macro re-export and public handler/companion re-export under a new name. Crate-/parent-visible adapters work for their authorized callers. An external call across a private module boundary fails. |
| What survives renaming? | A fixed absolute path compiles under the canonical Cargo name but fails under a Cargo alias. Resolving the declaring consumer's alias compiles with the otherwise identical handler and adapter logic, even with same-named local items. The package's unit-test crate also resolves its own runtime path. |
| What happens on unsupported input? | Generics, direct borrowed parameters, unsafe handlers and destructured parameters give diagnostics at their source. An existing module with the generated companion's name yields a compiler collision diagnostic. |
| What has not been solved? | Moving signature tokens into a nested module changes the meaning of `super::` paths. A negative fixture preserves this result. The spike does not promise arbitrary body/parameter attributes, indirect facade-only invocation without a recognized consumer dependency, multiple aliases of the same package, or every visibility and re-export shape. |

## Recommendation

Keep the direction of preserving the original function and generating a
separate adapter behind explicitly composed metadata. Continue testing
manifest-aware absolute paths rather than hard-coding the exported crate
name. The helper adds host-side dependencies; this spike does not approve
those dependencies for production or measure their cost. Before selecting a
descriptor/adapter representation in 01.02, compare generating the invoker
in the original lexical module against explicitly handling relative signature
paths, including collision and visibility fixtures for either approach.
Build on [SPEC-02 and SPEC-06](../../docs/specifications/commands.md), without
treating these synthetic descriptor fields as production API.
