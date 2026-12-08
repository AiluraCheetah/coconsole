use std::{
    fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn run_hook(message: &str, name: &str) -> std::process::Output {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is after UNIX epoch")
        .as_nanos();
    let message_path = std::env::temp_dir().join(format!(
        "commitlint-hook-{}-{name}-{nonce}",
        std::process::id()
    ));
    fs::write(&message_path, message).expect("write temporary commit message");

    let project_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("CLI crate is nested in the workspace");
    let binary_path =
        std::env::var("CARGO_BIN_EXE_commitlint-hook").expect("Cargo provides the test binary");
    let output = Command::new(binary_path)
        .arg(&message_path)
        .current_dir(project_root)
        .output()
        .expect("run commitlint hook");

    fs::remove_file(message_path).expect("remove temporary commit message");
    output
}

#[test]
fn accepts_valid_commit_without_optional_scope() {
    let output = run_hook("feat: support commit linting\n", "no-scope");
    assert!(
        output.status.success(),
        "unexpected failure: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn rejects_commit_type_outside_project_configuration() {
    let output = run_hook("unknown(cli): invalid type\n", "unknown-type");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("type unknown is not allowed"));
}

#[test]
fn rejects_empty_commit_message() {
    let output = run_hook("", "empty");
    assert!(!output.status.success());
}
