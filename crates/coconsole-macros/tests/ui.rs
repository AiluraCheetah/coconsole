//! UI tests for macro expansions and diagnostics, via trybuild.
//!
//! The standard pass/fail fixture sets live here as blessed `.stderr`
//! snapshots next to their sources. Cases that need per-case Cargo
//! features or dependency spellings (JSON on/off, tokio-multithread app,
//! consumer alias spellings) stay in `run-fixtures.py`, which builds
//! isolated projects per case.

#[test]
fn pass_cases() {
    let t = trybuild::TestCases::new();
    t.pass("tests/fixtures/hook-adapters.rs");
    t.pass("tests/fixtures/command.rs");
    t.pass("tests/fixtures/service.rs");
    t.pass("tests/fixtures/singleton.rs");
    t.pass("tests/fixtures/positionals.rs");
    t.pass("tests/fixtures/flags.rs");
    t.pass("tests/fixtures/help-text.rs");
    t.pass("tests/fixtures/groups.rs");
    t.pass("tests/fixtures/native-returns.rs");
    t.pass("tests/fixtures/machine-mode.rs");
    t.pass("tests/fixtures/output-derive.rs");
    t.pass("tests/fixtures/config-derive.rs");
    t.pass("tests/fixtures/container.rs");
    t.pass("tests/fixtures/app-sync.rs");
}

#[test]
fn fail_cases() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/fixtures/cli-migration.rs");
    t.compile_fail("tests/fixtures/invalid-hooks.rs");
    t.compile_fail("tests/fixtures/invalid-singleton.rs");
    t.compile_fail("tests/fixtures/invalid-service.rs");
    t.compile_fail("tests/fixtures/gates.rs");
    t.compile_fail("tests/fixtures/invalid-activation.rs");
    t.compile_fail("tests/fixtures/positional-conflicts.rs");
    t.compile_fail("tests/fixtures/invalid-help.rs");
    t.compile_fail("tests/fixtures/flag-conflicts.rs");
    t.compile_fail("tests/fixtures/group-conflicts.rs");
    t.compile_fail("tests/fixtures/handwritten-group.rs");
    t.compile_fail("tests/fixtures/invalid-returns.rs");
    t.compile_fail("tests/fixtures/invalid-machine-mode.rs");
    t.compile_fail("tests/fixtures/invalid-config-derive.rs");
    t.compile_fail("tests/fixtures/invalid-command-validate.rs");
    t.compile_fail("tests/fixtures/duplicate-preservation.rs");
}
