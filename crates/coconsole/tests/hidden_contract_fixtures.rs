use std::path::PathBuf;
use std::process::Command;

fn check_fixture(name: &str) {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
        .join("Cargo.toml");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let target_dir = std::env::temp_dir()
        .join("coconsole-hidden-contract-fixtures")
        .join(name);
    let output = Command::new(cargo)
        .args(["check", "--manifest-path"])
        .arg(&manifest)
        .args(["--locked", "--quiet"])
        .env("CARGO_TARGET_DIR", &target_dir)
        .output()
        .unwrap_or_else(|error| panic!("failed to run cargo for fixture {name}: {error}"));

    assert!(
        output.status.success(),
        "fixture {name} failed to compile\nstatus: {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

#[test]
fn canonical_dependency_compiles_against_hidden_contract() {
    check_fixture("canonical");
}

#[test]
fn aliased_dependency_compiles_against_hidden_contract() {
    check_fixture("aliased");
}
