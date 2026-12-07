use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

struct Repo(PathBuf);

impl Repo {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let repo = Self(
            std::env::temp_dir().join(format!("staged-rustfmt-{}-{nonce}", std::process::id())),
        );
        fs::create_dir(&repo.0).unwrap();
        repo.git(&["init", "--quiet", "--template="]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo
    }

    fn git(&self, args: &[&str]) -> Vec<u8> {
        let output = Command::new("git")
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    }

    fn write(&self, name: &str, contents: &str) {
        fs::write(self.0.join(name), contents).unwrap();
    }

    fn run(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_staged-rustfmt"))
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn accepts_formatted_index_and_preserves_unstaged_changes() {
    let repo = Repo::new();
    let path = "module with spaces.rs";
    repo.write(path, "mod unrelated;\n");
    repo.git(&["add", "--", path]);
    repo.write("unrelated.rs", "this is not valid Rust");
    let working = "mod unrelated;\nfn bad( ){ }\n";
    repo.write(path, working);
    let index = repo.git(&["write-tree"]);

    let output = repo.run();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(repo.git(&["write-tree"]), index);
    assert_eq!(fs::read_to_string(repo.0.join(path)).unwrap(), working);
}

#[test]
fn rejects_unformatted_index_even_when_working_copy_is_formatted() {
    let repo = Repo::new();
    let path = "example.rs";
    repo.write(path, "async fn demo( ){ }\n");
    repo.git(&["add", "--", path]);
    let working = "async fn demo() {}\n";
    repo.write(path, working);
    let index = repo.git(&["write-tree"]);

    let output = repo.run();
    assert!(!output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains(path));
    assert_eq!(repo.git(&["write-tree"]), index);
    assert_eq!(fs::read_to_string(repo.0.join(path)).unwrap(), working);
}

#[test]
fn skips_non_rust_and_deleted_rust_files() {
    let repo = Repo::new();
    repo.write("deleted.rs", "not valid Rust");
    repo.git(&["add", "--", "deleted.rs"]);
    repo.git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.invalid",
        "-c",
        "commit.gpgsign=false",
        "-c",
        "core.hooksPath=missing-hooks",
        "commit",
        "-qm",
        "test: seed repository",
    ]);
    repo.git(&["rm", "--", "deleted.rs"]);
    repo.write("notes.md", "not valid Rust");
    repo.git(&["add", "--", "notes.md"]);

    let output = repo.run();
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn accepts_formatted_crlf_without_ignoring_a_missing_final_newline() {
    let repo = Repo::new();
    let path = "example.rs";
    repo.write(path, "async fn demo() {}\r\n");
    repo.git(&["add", "--", path]);
    assert!(repo.run().status.success());

    repo.write(path, "async fn demo() {}");
    repo.git(&["add", "--", path]);
    assert!(!repo.run().status.success());
}
