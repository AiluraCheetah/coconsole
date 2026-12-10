# Coconsole — local development shortcuts.
#
# Targets mirror the commands documented in AGENTS.md ("Development and
# verification") and docs/quality.md. Those documents are the source of
# truth: when a documented command changes, update it here in the same
# change. CI (.github/workflows/rust-ci.yml) runs the same commands
# directly and does not use this file.

# Python executable name differs by platform (`python` vs `python3`);
# override when needed, e.g. `make verify PYTHON=python`.
PYTHON ?= python3

# rumdl runs via uvx by default; override with a native install when
# available, e.g. `make markdown-check RUMDL=rumdl` after `cargo install rumdl`.
RUMDL ?= uvx rumdl

help:
	@echo "Coconsole — available targets:"
	@echo "  make verify              Run the full local quality gate"
	@echo "  make fmt                 Format the workspace (apply)"
	@echo "  make fmt-check           Check formatting without changes"
	@echo "  make clippy              Lint with warnings denied"
	@echo "  make check               Check the workspace (default features)"
	@echo "  make test                Test the workspace (default features)"
	@echo "  make check-minimal       Check the minimal facade (--no-default-features)"
	@echo "  make test-minimal        Test the minimal facade (--no-default-features)"
	@echo "  make test-scripts        Run the Python script tests"
	@echo "  make check-architecture  Enforce the declared crate boundaries"
	@echo "  make fixtures            Run the downstream macro diagnostic fixtures"
	@echo "  make test-tools          Test the internal-tools hooks crate"
	@echo "  make code-analysis       Optional code-metrics gate (needs rust-code-analysis-cli)"
	@echo "  make markdown-check      Lint Markdown with rumdl (optional)"
	@echo "  make markdown-fmt        Format Markdown with rumdl (apply fixes)"
	@echo "  make diff-check          Check for whitespace errors in the diff"
	@echo "  make clean               Remove build artifacts (cargo clean)"
	@echo ""
	@echo "Override the Python executable with PYTHON=..., e.g. make verify PYTHON=python"

.PHONY: help verify fmt fmt-check clippy check test check-minimal test-minimal test-scripts check-architecture fixtures test-tools code-analysis markdown-check markdown-fmt diff-check clean

# Full local quality gate: both feature sets, script tests, architecture
# guard, macro fixtures, and the diff whitespace check. `code-analysis`
# and `markdown-check` stay out: they need optional external binaries
# (rust-code-analysis-cli; rumdl via uvx or cargo), and markdown-check
# additionally needs a calibrated MD013 line-length baseline first.
verify: fmt-check clippy check test check-minimal test-minimal test-scripts check-architecture fixtures test-tools diff-check

fmt:
	cargo fmt --all

fmt-check:
	cargo fmt --all -- --check

clippy:
	cargo clippy --workspace --all-targets --locked -- -D warnings

check:
	cargo check --workspace --locked

test:
	cargo test --workspace --locked

check-minimal:
	cargo check -p coconsole --no-default-features --locked

test-minimal:
	cargo test -p coconsole --no-default-features --locked

test-scripts:
	$(PYTHON) -m unittest discover -s scripts -p "test_*.py"

check-architecture:
	$(PYTHON) scripts/check_architecture.py

fixtures:
	cargo fetch --locked
	$(PYTHON) crates/coconsole-macros/tests/run-fixtures.py

test-tools:
	cargo test --locked --manifest-path crates/coconsole-internal-tools/Cargo.toml

code-analysis:
	$(PYTHON) scripts/run_code_analysis.py

markdown-check:
	$(RUMDL) check .

markdown-fmt:
	$(RUMDL) fmt .

diff-check:
	git diff --check

clean:
	cargo clean
