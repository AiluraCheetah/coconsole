# 01.04: Clap hierarchy and scope

Evidence for [#26](https://github.com/ailuracollective/coconsole/issues/26).
Isolated unpublished workspace, Rust 1.100.1, Clap 4.6.10 (locked):

```sh
cd experiments/01-04-clap-hierarchy
cargo fmt --all -- --check
cargo test --locked --workspace -- --nocapture
cargo clippy --locked --workspace --all-targets -- -D warnings
```

| Scenario | Observed behavior |
| --- | --- |
| Root-only app with required `item` | `poc -v record` reads the root flag and positional. |
| Nested `tools run job` with global `-v` | Before, between levels, or after the leaf argument gives true at root and leaf. |
| Root `i` vs `t i job` | The same alias is scoped: the canonical names are `inspect` and `tools/run`. |
| Local duplicates an inherited long flag or short flag | Fixture preflight rejects visible collisions by long and short channel. |
| Alias equals a sibling's canonical name | Fixture scope preflight rejects it, but independent scopes may reuse an alias. |
| Malformed raw Clap builder with duplicate `--verbose` | Clap debug validation panics (caught by fixture); do not rely on parser construction to convert malformed declarations into user input errors. |
| Root has required positional and subcommand `run` | Default `poc run` fails missing root positional. `subcommand_negates_reqs(true)` admits `poc run` as the child and `poc record` as the positional mode. |

The explicit check returns diagnostics during application composition, whereas
the native debug check demonstrates why a POC should not rely on debug-only
validation. Recommend preflight of CLI metadata per scope, including
inherited globals, then building Clap from validated metadata. Coexistence of
root and subcommands remains unresolved: the opt-in test only demonstrates
candidate behavior. The fixture does not approve handling of data tokens
that equal subcommand names, repeated globals split across levels, custom
aliases for flags, conflicts involving built-in options, or help formatting.

Observed: six tests, rustfmt and strict Clippy passed on Rust 1.100.1 (x86_64
Linux). Debug duplicate-option panic is intentional and caught.
