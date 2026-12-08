//! Real downstream binaries exercise the minimum public declarative surface.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

struct Executables(PathBuf);

impl Executables {
    fn build() -> Self {
        let manifest =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/executable/Cargo.toml");
        let directory =
            env::temp_dir().join(format!("coconsole-executable-{}", std::process::id()));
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

#[test]
fn public_root_and_nested_apps_preserve_streams_display_paths_and_exit_codes() {
    let bins = Executables::build();

    // Root invokes directly, without a synthetic subcommand or console.rs.
    let root = "fixture-root";
    let output = bins.run(root, &["19", "23"], 0);
    assert_eq!(output.stdout, b"42\n");
    assert!(output.stderr.is_empty());

    // Clap accepts a raw token but the generated typed binder rejects it.
    let output = bins.run(root, &["bad", "23"], 2);
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("left"));

    // Help/version succeed without the arguments the handler requires.
    let output = bins.run(root, &["-h"], 0);
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("fixture-root") && help.contains("<left>") && help.contains("<right>"));
    assert!(!help.contains("--json"));
    assert!(output.stderr.is_empty());
    let output = bins.run(root, &["--version"], 0);
    assert_eq!(output.stdout, b"fixture-root 0.1.0\n");
    assert!(output.stderr.is_empty());

    // Both nested group levels are required; absent boolean defaults to false.
    let nested = "fixture-nested";
    for (args, text) in [
        (
            &["project", "ci", "build", "linux"][..],
            &b"linux:debug\n"[..],
        ),
        (
            &["project", "ci", "build", "linux", "-r"][..],
            &b"linux:release\n"[..],
        ),
    ] {
        let output = bins.run(nested, args, 0);
        assert_eq!(output.stdout, text);
        assert!(output.stderr.is_empty());
    }
    let output = bins.run(nested, &["help", "project", "ci", "build"], 0);
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("project ci build") && help.contains("--release"));
    assert!(!help.contains("--json"));
    assert!(output.stderr.is_empty());
    let output = bins.run(nested, &["project", "ci", "build", "--unknown"], 2);
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--unknown"));
    let output = bins.run(nested, &["project", "ci", "status"], 7);
    assert!(output.stdout.is_empty() && output.stderr.is_empty());

    // The canonical registration name and its explicit alias select one command.
    let output = bins.run(nested, &["project", "ci", "st"], 7);
    assert!(output.stdout.is_empty() && output.stderr.is_empty());
    let output = bins.run(nested, &["project", "ci", "show-status"], 2);
    assert!(output.stdout.is_empty());
    let output = bins.run(nested, &["project", "ci", "--help"], 0);
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("status") && help.contains("[alias: st]"));
    assert!(!help.contains("show-status"));
    let output = bins.run(nested, &["help", "project", "ci", "st"], 0);
    assert!(String::from_utf8_lossy(&output.stdout).contains("project ci status"));

    // Help bypasses return eligibility; invocation rejects before I/O.
    let output = bins.run(nested, &["help", "project", "ci", "unsupported"], 0);
    assert!(String::from_utf8_lossy(&output.stdout).contains("<marker>"));
    assert!(output.stderr.is_empty());
    let marker = bins.0.join("handler-ran");
    let output = bins.run(
        nested,
        &["project", "ci", "unsupported", marker.to_str().unwrap()],
        1,
    );
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unsupported handler return"));
    assert!(!marker.exists());

    // One declared group binds the same typed values at each nesting level.
    let global = "fixture-global";
    for args in [
        ["--loud", "--jobs", "3", "project", "inspect", "target"],
        ["project", "-v", "--jobs", "3", "inspect", "target"],
        ["project", "inspect", "target", "--verbose", "--jobs", "3"],
    ] {
        let output = bins.run(global, &args, 0);
        assert_eq!(output.stdout, b"target:true:3:false\n");
        assert!(output.stderr.is_empty());
    }
    let output = bins.run(
        global,
        &["project", "inspect", "target", "--jobs", "3", "--detail"],
        0,
    );
    assert_eq!(output.stdout, b"target:false:3:true\n");

    // Alias/canonical repeats across levels and at one level are invalid.
    for args in [
        &[
            "--verbose",
            "--jobs",
            "3",
            "project",
            "inspect",
            "target",
            "--loud",
        ][..],
        &[
            "project",
            "inspect",
            "target",
            "--jobs",
            "3",
            "--verbose",
            "-v",
        ][..],
    ] {
        let output = bins.run(global, args, 2);
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains("--verbose"));
    }

    // Typed validation occurs even when the selected handler ignores the group.
    let output = bins.run(global, &["project", "plain", "--jobs", "bad"], 2);
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("jobs"));
    let output = bins.run(global, &["project", "plain", "--jobs", "3", "--detail"], 2);
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--detail"));

    let output = bins.run(global, &["project", "mismatch", "--jobs", "3"], 1);
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("different #[globals] type"));

    // Display paths do not require values; help advertises only effective options.
    let output = bins.run(global, &["project", "--help"], 0);
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("--verbose") && !help.contains("--detail"));
    let output = bins.run(global, &["help", "project", "inspect"], 0);
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("--verbose") && help.contains("--detail"));
    let output = bins.run(global, &["--version"], 0);
    assert_eq!(output.stdout, b"fixture-global 0.1.0\n");

    // Injected parameters resolve after CLI/global binding, only for the
    // selected leaf: owned repo (via config), shared store, concrete + trait
    // views of one reader allocation, a present label, and an absent optional.
    let di = "fixture-di";
    let output = bins.run(di, &["show", "5", "--jobs", "3"], 0);
    assert_eq!(output.stdout, b"5:11:1:7:true:L1:true:3\n");
    assert_eq!(
        output.stderr,
        b"construct:config\nconstruct:repo\nconstruct:store\nconstruct:reader_impl\nconstruct:label\n"
    );

    // Help/version/usage errors are non-executing: no constructor trace.
    let output = bins.run(di, &["show", "--help"], 0);
    assert!(output.stderr.is_empty());
    assert!(String::from_utf8_lossy(&output.stdout).contains("<left>"));
    let output = bins.run(di, &["--version"], 0);
    assert_eq!(output.stdout, b"fixture-di 0.1.0\n");
    assert!(output.stderr.is_empty());
    let output = bins.run(di, &["show", "bad", "--jobs", "3"], 2);
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("left"), "{stderr}");
    assert!(!stderr.contains("construct:"), "{stderr}");

    // A failing constructor aborts before handler effects and before any
    // other leaf's services are constructed.
    let marker = bins.0.join("di-handler-ran");
    let output = bins.run(di, &["boom", marker.to_str().unwrap(), "--jobs", "3"], 1);
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("construct:broken"), "{stderr}");
    assert!(stderr.contains("boom-constructor"), "{stderr}");
    assert!(!stderr.contains("construct:repo"), "{stderr}");
    assert!(!marker.exists());

    // A non-DI sibling in the same application constructs nothing.
    let output = bins.run(di, &["plain", "--jobs", "3"], 0);
    assert_eq!(output.stdout, b"plain\n");
    assert!(output.stderr.is_empty());
}
