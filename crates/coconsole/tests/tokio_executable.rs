//! Downstream binaries exercise the public `run_tokio` wrappers (#200,
//! #201): root and nested creation, the multithread draft opt-in, help
//! without a runtime, and refusal from inside an existing runtime with
//! the handler never polled.

#![cfg(feature = "tokio")]

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

struct Executables(PathBuf);

impl Executables {
    fn build() -> Self {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/tokio-executable/Cargo.toml");
        let directory =
            env::temp_dir().join(format!("coconsole-tokio-executable-{}", std::process::id()));
        let directory = Self(directory);
        let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let build = Command::new(cargo)
            .args(["build", "--bins", "--locked", "--quiet", "--manifest-path"])
            .arg(manifest)
            .args(["--target-dir"])
            .arg(&directory.0)
            .env_remove("CARGO_BUILD_TARGET")
            .output()
            .expect("start fixture build");
        assert!(
            build.status.success(),
            "fixture build failed: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        directory
    }

    fn run(&self, name: &str, args: &[&str], status: i32) -> Output {
        let executable = self
            .0
            .join("debug")
            .join(format!("{name}{}", env::consts::EXE_SUFFIX));
        let output = Command::new(executable)
            .args(args)
            .output()
            .expect("start downstream command");
        assert_eq!(
            output.status.code(),
            Some(status),
            "{name} {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output
    }
}

impl Drop for Executables {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// One test owns one fixture build: parallel tests would race on the shared
// per-process target directory (the precedent in `executable_facade.rs`).
#[test]
fn public_run_tokio_wrappers_create_and_refuse_runtimes() {
    let bins = Executables::build();

    let output = bins.run("fixture-tokio-root", &["World"], 0);
    assert_eq!(output.stdout, b"Hello, World on CurrentThread\n");
    assert!(output.stderr.is_empty());

    let output = bins.run("fixture-tokio-root", &["--help"], 0);
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("fixture-tokio-root"), "{help}");
    assert!(output.stderr.is_empty());

    let output = bins.run("fixture-tokio-nested", &["show"], 0);
    assert_eq!(output.stdout, b"CurrentThread\n");
    assert!(output.stderr.is_empty());

    let output = bins.run("fixture-tokio-multithread", &[], 0);
    assert_eq!(output.stdout, b"MultiThread\n");
    assert!(output.stderr.is_empty());

    let output = bins.run("fixture-tokio-inside", &[], 1);
    assert!(output.stdout.is_empty(), "handler output leaked");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("already inside a Tokio runtime"),
        "{stderr}"
    );
    assert!(stderr.contains("run_async"), "{stderr}");
}
