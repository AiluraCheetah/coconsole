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

## Makefile shortcuts

The root [`Makefile`](../Makefile) mirrors these commands for Unix-like
shells (including Git Bash on Windows). `make help` lists the targets;
`make verify` runs the full local gate: both feature sets, the script
tests, the architecture guard, the macro diagnostic fixtures, the
internal-tools tests, and `git diff --check`. Target names are
differentiated by scope: bare names are global (`make check` runs
every static check, `make fmt` applies both formatters), `-md` is
Markdown-only (`make check-md`), and `-rs` is Rust-only
(`make check-rs`). `make verify` is `make check` plus tests and
fixtures. CI does not use the
`Makefile`; it runs the same commands directly. This page and `AGENTS.md`
remain the source of truth — update the `Makefile` in the same change when
a documented command changes. If the Python executable has another name,
pass it explicitly, for example `make verify PYTHON=python`.

Optional code metrics (requires `rust-code-analysis-cli` at the version
pinned by `crates/coconsole-internal-tools`; install it with
`cargo install --locked rust-code-analysis-cli --version <pinned version>`):

```sh
rm -rf target/rust-code-analysis
mkdir -p target/rust-code-analysis
rust-code-analysis-cli -m -O json --pr \
  -p crates \
  -X '**/target/**' \
  -X '**/tests/**' \
  -X '**/tests.rs' \
  -X '**/tests/fixtures/**' \
  -o target/rust-code-analysis
```

The same gate runs locally through `python3 scripts/run_code_analysis.py`,
which reads its paths, excludes, and thresholds from
[`rust-code-analysis.toml`](../rust-code-analysis.toml). The CLI does not
read that file itself; the runner translates it into CLI flags and
enforces the thresholds, exiting nonzero on any violation. The TOML
values deliberately duplicate the workflow inputs, and
`scripts/test_code_analysis_gate.py` fails if the two sides drift apart.

The Rust code analysis workflow enforces these metrics as a quality gate
with per-file thresholds calibrated from the measured distribution;
see the calibration note in that workflow before changing a value.

Optional Markdown lint and format (requires `uvx`, or a native `rumdl`
binary installed with `cargo install rumdl`):

```sh
make check-md
make fmt-md
make markdown-check
```

The [`.rumdl.toml`](../.rumdl.toml) config excludes `.github/`,
`.ailura/`, and the vendored `.agents/skills/` tree. Like
`code-analysis`, the full-report `markdown-check` stays out of
`make verify` for now: the default MD013 line-length rule (80
columns) flags many existing long prose lines, so it needs a
calibrated baseline before it can gate locally. The gated
`lint-md`/`check-md` targets and Markdown CI
([`markdown-ci.yml`](../.github/workflows/markdown-ci.yml)) run the
same check with MD013 disabled until that calibration lands;
`markdown-check` above is the full local report.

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
useful threshold or gap. The one exception is the code-metrics gate in
`.github/workflows/rust-code-analysis.yml`: its per-file thresholds were set
from the measured distribution of this codebase (2026-12-08) and act as a
ratchet — tighten them as files shrink, and split a file rather than raise
a threshold to let it grow.
