#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_coconsole-poc-toml-persistence");
const INITIAL: &str =
    "# preserved heading\ncounter = 0  # keep this\n\n[unknown]\nx = 'unchanged'\n";

fn setup(raw: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("config.toml");
    fs::write(&path, raw).unwrap();
    (directory, path)
}

fn run(path: &Path, args: &[&str]) -> std::process::Output {
    Command::new(BIN).arg(path).args(args).output().unwrap()
}

#[test]
fn preserves_document_and_permissions() {
    let (_directory, path) = setup(INITIAL);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    assert!(run(&path, &[]).status.success());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        INITIAL.replace("counter = 0", "counter = 1")
    );
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o640
    );
}

#[test]
fn precommit_fault_preserves_original_then_retry_works() {
    let (directory, path) = setup(INITIAL);
    let out = run(&path, &["--inject-before-rename"]);
    assert!(!out.status.success());
    assert_eq!(out.stderr, b"transaction failed: Injected\n");
    assert_eq!(fs::read_to_string(&path).unwrap(), INITIAL);
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 2); // only source + lock
    assert!(run(&path, &[]).status.success());
}

#[test]
fn postcommit_fault_reports_possible_durability_loss_without_rollback_claim() {
    let (_directory, path) = setup(INITIAL);
    let out = run(&path, &["--inject-after-rename"]);
    assert!(!out.status.success());
    assert_eq!(out.stderr, b"transaction failed: CommittedUndurable\n");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        INITIAL.replace("counter = 0", "counter = 1")
    );
}

#[test]
fn process_environment_values_never_enter_the_selected_toml_document() {
    let (_directory, path) = setup(INITIAL);
    let out = Command::new(BIN)
        .arg(&path)
        .env("COCO_TOKEN", "never-persist-this")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        INITIAL.replace("counter = 0", "counter = 1")
    );
}

#[test]
fn invalid_documents_fail_and_do_not_leak_or_change_bytes() {
    for raw in [
        "counter = 'secret-sentinel'\nunclosed = [",
        "counter = 'secret-sentinel'\n",
        "counter = -1\n",
        "counter = 9223372036854775807\n",
    ] {
        let (_directory, path) = setup(raw);
        let out = run(&path, &[]);
        assert!(!out.status.success());
        assert_eq!(out.stderr, b"transaction failed: Invalid\n");
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);
    }
}

#[test]
fn rejects_final_symlinks_for_config_and_lock() {
    let (directory, target) = setup(INITIAL);
    let alias = directory.path().join("alias.toml");
    symlink(&target, &alias).unwrap();
    assert!(!run(&alias, &[]).status.success());
    symlink(&target, directory.path().join("config.toml.lock")).unwrap();
    assert!(!run(&target, &[]).status.success());
    assert_eq!(fs::read_to_string(&target).unwrap(), INITIAL);
}

#[test]
fn child_processes_serialize_and_unlocked_readers_see_complete_documents() {
    let (_directory, path) = setup(INITIAL);
    for _ in 0..12 {
        let mut children: Vec<_> = (0..4)
            .map(|_| {
                Command::new(BIN)
                    .arg(&path)
                    .stderr(Stdio::inherit())
                    .spawn()
                    .unwrap()
            })
            .collect();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let document = fs::read_to_string(&path)
                .unwrap()
                .parse::<toml_edit::DocumentMut>()
                .unwrap();
            assert!(
                document
                    .get("counter")
                    .and_then(toml_edit::Item::as_integer)
                    .is_some()
            );
            assert_eq!(document["unknown"]["x"].as_str(), Some("unchanged"));
            let mut complete = true;
            for child in &mut children {
                match child.try_wait().unwrap() {
                    Some(status) => assert!(status.success()),
                    None => complete = false,
                }
            }
            if complete {
                break;
            }
            if Instant::now() >= deadline {
                for mut child in children {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                panic!("lock test timed out");
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        INITIAL.replace("counter = 0", "counter = 48")
    );
}
