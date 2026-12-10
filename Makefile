# Coconsole — local development shortcuts.
#
# Targets mirror the commands documented in AGENTS.md ("Development and
# verification") and docs/quality.md. Those documents are the source of
# truth: when a documented command changes, update it here in the same
# change. CI (.github/workflows/ci.yml) runs the same commands
# directly and does not use this file.
#
# Bare = global, `-md` = Markdown, `-rs` = Rust.

# Python executable name differs by platform (`python` vs `python3`);
# override when needed, e.g. `make verify PYTHON=python`.
PYTHON ?= python3

# Native rumdl preferred; uvx otherwise.
ifeq ($(shell command -v rumdl),)
RUMDL ?= uvx rumdl
else
RUMDL ?= rumdl
endif

help:
	@echo "Coconsole — available targets:"
	@echo "  make verify              Full gate: check + tests + fixtures"
	@echo "  make check               Global checks (format, lint, cargo)"
	@echo "  make check-md            Markdown checks (gated rumdl)"
	@echo "  make check-rs            Rust checks (default + minimal cargo)"
	@echo "  make fmt                 Format Rust and Markdown (apply)"
	@echo "  make fmt-check           Check Rust and Markdown formatting"
	@echo "  make lint                Lint Rust and Markdown"
	@echo "  (suffixes: -md Markdown-only, -rs Rust-only)"
	@echo "  make test                Test the workspace (default features)"
	@echo "  make test-minimal        Test the minimal facade (--no-default-features)"
	@echo "  make test-scripts        Run the Python script tests"
	@echo "  make fixtures            Run the downstream macro diagnostic fixtures"
	@echo "  make test-tools          Test the internal-tools hooks crate"
	@echo "  make code-analysis       Code-metrics gate (needs rust-code-analysis-cli)"
	@echo "  make diff-check          Check for whitespace errors in the diff"
	@echo "  make clean               Remove build artifacts (cargo clean)"
	@echo ""
	@echo "Override the Python executable with PYTHON=..., e.g. make verify PYTHON=python"

.PHONY: help verify check check-md check-md-full check-rs check-rs-default check-rs-minimal fmt fmt-rs fmt-md fmt-check fmt-check-rs fmt-check-md lint lint-rs lint-md clippy test test-minimal test-scripts check-architecture fixtures test-tools code-analysis diff-check clean

# Full gate; exclusions explained in docs/quality.md.
verify: check test test-minimal test-scripts fixtures test-tools diff-check

fmt-rs:
	cargo fmt --all

fmt-check-rs:
	cargo fmt --all -- --check

clippy:
	cargo clippy --workspace --all-targets --locked -- -D warnings

check-rs-default:
	cargo check --workspace --locked

test:
	cargo test --workspace --locked

check-rs-minimal:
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

# Flags mirror the CI analysis job in ci.yml.
code-analysis:
	rm -rf target/rust-code-analysis
	mkdir -p target/rust-code-analysis
	rust-code-analysis-cli -m -O json --pr -p crates -X '**/target/**' -X '**/tests/**' -X '**/tests.rs' -X '**/tests/fixtures/**' -o target/rust-code-analysis

check-md-full:
	$(RUMDL) check .

fmt-md:
	$(RUMDL) fmt .

fmt-check-md:
	$(RUMDL) fmt --check .

# MD013 disabled pending baseline calibration.
lint-md:
	$(RUMDL) check --disable MD013 .

fmt: fmt-rs fmt-md

fmt-check: fmt-check-rs fmt-check-md

lint-rs: clippy check-architecture

lint: lint-rs lint-md

check-rs: check-rs-default check-rs-minimal

check-md: lint-md

check: fmt-check-rs lint check-rs

diff-check:
	git diff --check

clean:
	cargo clean
