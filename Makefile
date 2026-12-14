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
	@echo "Coconsole — local development shortcuts."
	@echo ""
	@echo "Gates:"
	@printf "  make %-28s %s\n" verify "Full gate: check + tests + fixtures"
	@printf "  make %-28s %s\n" check "All checks: format, lint, cargo"
	@printf "  make %-28s %s\n" lint "Lint Rust and Markdown"
	@printf "  make %-28s %s\n" fmt-check "Check Rust and Markdown formatting"
	@echo ""
	@echo "Format:"
	@printf "  make %-28s %s\n" fmt "Format Rust and Markdown (apply)"
	@printf "  make %-28s %s\n" fmt-rs "Format Rust sources"
	@printf "  make %-28s %s\n" fmt-md "Format Markdown (rumdl fmt)"
	@printf "  make %-28s %s\n" fmt-check-rs "Check Rust formatting (cargo fmt --check)"
	@printf "  make %-28s %s\n" fmt-check-md "Check Markdown formatting (rumdl fmt --check)"
	@echo ""
	@echo "Rust checks:"
	@printf "  make %-28s %s\n" check-rs "Cargo check (default + minimal)"
	@printf "  make %-28s %s\n" check-rs-default "Cargo check (workspace, default features)"
	@printf "  make %-28s %s\n" check-rs-minimal "Cargo check (facade, --no-default-features)"
	@printf "  make %-28s %s\n" clippy "Clippy (workspace, all targets)"
	@printf "  make %-28s %s\n" clippy-signals "Clippy with the signals feature"
	@printf "  make %-28s %s\n" clippy-all-features "Clippy (workspace, all targets, all features)"
	@printf "  make %-28s %s\n" lint-rs "Lint Rust only (clippy + guards)"
	@echo ""
	@echo "Markdown checks:"
	@printf "  make %-28s %s\n" check-md "Markdown lint (rumdl, MD013 enforced)"
	@printf "  make %-28s %s\n" check-md-full "Markdown lint (same full report)"
	@printf "  make %-28s %s\n" lint-md "Markdown lint (grouped under lint)"
	@echo ""
	@echo "Tests:"
	@printf "  make %-28s %s\n" test "Test the workspace (default features)"
	@printf "  make %-28s %s\n" test-minimal "Test the facade (--no-default-features)"
	@printf "  make %-28s %s\n" test-signals "Test the signal bridge (signals, signals+tokio)"
	@printf "  make %-28s %s\n" test-environment "Test the environment source (config environment feature)"
	@printf "  make %-28s %s\n" test-scripts "Run the Python script tests"
	@printf "  make %-28s %s\n" test-tools "Test the internal-tools hooks crate"
	@printf "  make %-28s %s\n" fixtures "Run the downstream macro diagnostic fixtures"
	@echo ""
	@echo "Guards and analysis:"
	@printf "  make %-28s %s\n" check-architecture "Architecture guard (scripts/check_architecture.py)"
	@printf "  make %-28s %s\n" check-test-organization "Test-organization guard (stage 00.08)"
	@printf "  make %-28s %s\n" code-analysis "Code-metrics gate (needs rust-code-analysis-cli)"
	@printf "  make %-28s %s\n" semgrep "Semgrep scan (local rules + p/rust)"
	@printf "  make %-28s %s\n" sonar-dry-run "SonarQube local dry-run (no server contact)"
	@echo ""
	@echo "Misc:"
	@printf "  make %-28s %s\n" diff-check "Check the diff for whitespace errors"
	@printf "  make %-28s %s\n" clean "Remove build artifacts (cargo clean)"
	@printf "  make %-28s %s\n" help "Show this list"
	@echo ""
	@echo "Override the Python executable with PYTHON=..., e.g. make verify PYTHON=python"

.PHONY: help verify check lint fmt-check \
	fmt fmt-rs fmt-md fmt-check-rs fmt-check-md \
	check-rs check-rs-default check-rs-minimal clippy clippy-signals clippy-all-features lint-rs \
	check-md check-md-full lint-md \
	test test-minimal test-signals test-environment test-scripts test-tools fixtures \
	check-architecture check-test-organization code-analysis semgrep sonar-dry-run \
	diff-check clean

# --- Gates ---

# Full gate; exclusions explained in docs/quality.md.
verify: check test test-minimal test-signals test-environment test-scripts fixtures test-tools diff-check

check: fmt-check-rs lint check-rs

lint: lint-rs lint-md

fmt-check: fmt-check-rs fmt-check-md

# --- Format ---

fmt: fmt-rs fmt-md

fmt-rs:
	cargo fmt --all

fmt-md:
	$(RUMDL) fmt .

fmt-check-rs:
	cargo fmt --all -- --check

fmt-check-md:
	$(RUMDL) fmt --check .

# --- Rust checks ---

check-rs: check-rs-default check-rs-minimal

check-rs-default:
	cargo check --workspace --locked

check-rs-minimal:
	cargo check -p coconsole --no-default-features --locked

clippy:
	cargo clippy --workspace --all-targets --locked -- -D warnings

clippy-signals:
	cargo clippy -p coconsole --all-targets --features signals --locked -- -D warnings

clippy-json:
	cargo clippy -p coconsole --all-targets --features json --locked -- -D warnings

clippy-all-features:
	cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

lint-rs: clippy clippy-signals clippy-json clippy-all-features check-architecture check-test-organization

# --- Markdown checks ---

# MD013 enforced at 80 columns; .rumdl.toml enables reflow for
# prose and exempts code blocks, whose lines cannot wrap.
lint-md:
	$(RUMDL) check .

check-md: lint-md

check-md-full:
	$(RUMDL) check .

# --- Tests ---

test:
	cargo test --workspace --locked

test-minimal:
	cargo test -p coconsole --no-default-features --locked

test-signals:
	cargo test -p coconsole --no-default-features --features signals --test signal_cancellation --locked
	cargo test -p coconsole --no-default-features --features signals,tokio --test signal_cancellation --locked

test-environment:
	cargo test -p coconsole-config --features environment --locked

test-scripts:
	$(PYTHON) -m unittest discover -s scripts -p "test_*.py"

test-tools:
	cargo test --locked --manifest-path tools/internal-tools/Cargo.toml

fixtures:
	cargo fetch --locked
	$(PYTHON) crates/coconsole-macros/tests/run-fixtures.py

# --- Guards and analysis ---

check-architecture:
	$(PYTHON) scripts/check_architecture.py

check-test-organization:
	$(PYTHON) scripts/check_test_organization.py --current-substage 00.08

# Flags and thresholds come from rust-code-analysis.toml.
code-analysis:
	$(PYTHON) scripts/run_code_analysis.py

# Local rules in .semgrep.yml plus the p/rust registry ruleset; the severity
# filter and --error gate are the same command the CI semgrep job runs.
semgrep:
	semgrep scan --config .semgrep.yml --config p/rust --severity WARNING --severity ERROR --error --metrics=off crates

# Local-only SonarQube check (no CI job, no server for now): resolves
# the [workspace.metadata.sonar] table plus SONAR_HOST_URL/SONAR_TOKEN
# from the environment and prints the would-be invocation without
# contacting any server (scanner install:
# cargo install cargo-sonar-scanner --version 1.1.0 --locked).
sonar-dry-run:
	cargo sonar-scanner --dry-run

# --- Misc ---

diff-check:
	git diff --check

clean:
	cargo clean
