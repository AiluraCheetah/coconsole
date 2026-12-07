# Local quality checks

Use the [pinned development toolchain](development.md) and Python 3.10 or
newer for the architecture checker. On systems where the executable is named
`python3`, substitute that name. The checker uses Cargo and Python's standard
library only; it is not a runtime dependency.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo check --workspace --locked
cargo test --workspace --locked
python -m unittest discover -s scripts -p "test_*.py"
python scripts/check_architecture.py
```

Optional code metrics (requires `cargo install rust-code-analysis-cli`):

```sh
rm -rf target/rust-code-analysis
mkdir -p target/rust-code-analysis
rust-code-analysis-cli -m -O json --pr \
  -p crates \
  -X '**/target/**' \
  -X '**/tests/fixtures/**' \
  -o target/rust-code-analysis
```

To reproduce the downstream macro diagnostic step, first fetch the pinned
workspace dependencies and then run the harness. The fixture builds are
offline and compare the compiler diagnostics and primary spans exactly.

```sh
cargo fetch --locked
python3 crates/coconsole-macros/tests/run-fixtures.py
```

The Rust CI quality job runs formatting, linting, the architecture checks,
and the macro fixture harness; build/test jobs run across platforms. See the [CI contract](ci.md) for triggers, expected jobs and required-check behavior.

## Architecture and exceptions

The checker enforces the [crate allowlist](architecture/crate-boundaries.md)
using declared Cargo package names, including aliases, optional and target
edges and dependency kinds. It also checks effective core, minimal facade
and default facade trees independently. When changing an agreed boundary,
update the allowlist documentation, the checker and its fixtures together.
Future optional paths need their own matrix entries when implemented.

Follow normal Rust error handling: propagate expected failures as typed
results and avoid ignoring fallible values. Workspace lints forbid unsafe
code and deny ignored must-use values and debugging macros. If evidence
ever requires unsafe, propose a reviewed architecture change and document
the invariant and tests first; do not relax the workspace lint casually.
Keep lint exceptions narrow, with a justification and a test when applicable.
Do not add blanket allows to hide unused/dead scaffolding.

Use Cargo dependency trees and code review to detect unused dependencies
before adding tools. Remove dead code and avoid public items that have no
supported consumer. Prefer idiomatic composition and small cohesive modules.
Review unusually large files, complex branching and repeated logic in PRs;
record examples and evaluate existing rustfmt, Clippy, Cargo and review
signals first. Do not introduce numerical limits or external complexity,
duplication or dependency-pruning tools until representative evidence shows a
useful threshold or gap. No such threshold or mandatory tool is selected.
