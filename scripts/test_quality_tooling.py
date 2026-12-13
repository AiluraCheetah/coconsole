"""Contract checks for Semgrep, SonarQube, Codecov, QA tiers, and the MSRV."""

import json
import shutil
import subprocess
import tempfile
import textwrap
import unittest
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:  # Python 3.10 fallback.
    try:
        import tomli as tomllib
    except ModuleNotFoundError:
        tomllib = None

try:
    import yaml
except ImportError:
    yaml = None

ROOT = Path(__file__).resolve().parents[1]


class SemgrepTests(unittest.TestCase):
    @unittest.skipUnless(yaml is not None, "PyYAML is not installed")
    def test_rules_ignore_and_ci_job(self):
        rules = {
            r["id"]: r
            for r in yaml.safe_load((ROOT / ".semgrep.yml").read_text())["rules"]
        }
        for rule_id in (
            "coconsole.rust.no-unsafe-blocks",
            "coconsole.rust.no-dbg-macro",
            "coconsole.rust.no-todo-macros",
        ):
            self.assertEqual("ERROR", rules[rule_id]["severity"])
        ignore = (ROOT / ".semgrepignore").read_text()
        self.assertIn("target/", ignore)
        self.assertIn("crates/coconsole-macros/tests/fixtures/", ignore)
        ci = yaml.safe_load((ROOT / ".github/workflows/ci.yml").read_text())
        job = ci["jobs"]["semgrep"]
        self.assertEqual({"contents": "read"}, job["permissions"])
        self.assertIn("timeout-minutes", job)
        self.assertIn("sha256:", job["container"]["image"])
        self.assertIn("semgrep", ci["jobs"]["gate"]["needs"])
        self.assertIn("security", ci["jobs"]["changes"]["outputs"])

    @unittest.skipUnless(shutil.which("semgrep"), "semgrep is not installed")
    def test_local_rules_fire_on_high_risk_probe(self):
        probe = textwrap.dedent("""
            fn a() { let x = unsafe { std::ptr::read(1 as *const u32) }; x; }
            fn b() { dbg!(1); }
            fn c() { todo!() }
        """)
        with tempfile.NamedTemporaryFile("w", suffix=".rs") as handle:
            handle.write(probe)
            handle.flush()
            out = subprocess.run(
                [
                    "semgrep",
                    "scan",
                    "--config",
                    str(ROOT / ".semgrep.yml"),
                    "--metrics=off",
                    "--json",
                    handle.name,
                ],
                capture_output=True,
                text=True,
                check=False,
            )
        ids = {r["check_id"] for r in json.loads(out.stdout)["results"]}
        self.assertEqual(
            {
                "coconsole.rust.no-unsafe-blocks",
                "coconsole.rust.no-dbg-macro",
                "coconsole.rust.no-todo-macros",
            },
            ids,
        )


class SonarTests(unittest.TestCase):
    @unittest.skipUnless(tomllib is not None, "tomllib/tomli is not installed")
    def test_metadata_holds_no_credentials(self):
        sonar = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"][
            "metadata"
        ]["sonar"]
        self.assertEqual("ailuracollective_coconsole", sonar["project-key"])
        self.assertEqual(["crates"], sonar["sources"])
        self.assertFalse([k for k in sonar if "host" in k or "token" in k])

    def test_sonar_runs_locally_only(self):
        # No CI workflow and no server instance yet: analysis is a
        # local-only dry run (see docs/quality.md). The metadata
        # table stays so an instance can be pointed at later.
        self.assertFalse((ROOT / ".github/workflows/sonarqube.yml").exists())
        makefile = (ROOT / "Makefile").read_text()
        self.assertIn("sonar-dry-run:", makefile)
        self.assertIn("cargo sonar-scanner --dry-run", makefile)


class CodecovTests(unittest.TestCase):
    @unittest.skipUnless(yaml is not None, "PyYAML is not installed")
    def test_coverage_job_uploads_lcov_to_codecov_pinned(self):
        qa = yaml.safe_load((ROOT / ".github/workflows/qa.yml").read_text())
        job = qa["jobs"]["coverage"]
        self.assertIs(job.get("continue-on-error"), True)
        self.assertNotIn("pull_request", job.get("if", ""))
        uploads = [
            step
            for step in job["steps"]
            if str(step.get("uses", "")).startswith("codecov/codecov-action@")
        ]
        self.assertEqual(1, len(uploads))
        upload = uploads[0]
        # SHA-pinned like the other third-party actions in this repo.
        pin = upload["uses"].split("@", 1)[1]
        self.assertEqual(40, len(pin))
        self.assertTrue(all(c in "0123456789abcdef" for c in pin))
        with_ = upload["with"]
        self.assertEqual("${{ secrets.CODECOV_TOKEN }}", with_["token"])
        self.assertEqual("./coverage.lcov", with_["files"])
        self.assertIs(with_["fail_ci_if_error"], True)

    @unittest.skipUnless(yaml is not None, "PyYAML is not installed")
    def test_codecov_config_has_no_thresholds_yet(self):
        config = yaml.safe_load((ROOT / "codecov.yml").read_text())
        # Baseline first, thresholds later (references/qa-toolchain.md):
        # the config must not grow status gates before several weekly
        # cycles show variance.
        self.assertNotIn("status", config.get("coverage", {}))


class QaTierTests(unittest.TestCase):
    @unittest.skipUnless(yaml is not None, "PyYAML is not installed")
    def test_nextest_is_scheduled_only_not_pr_duplicate(self):
        # The CI gate already runs `cargo test --workspace` (which
        # includes doctests) on three OSes; running nextest on PRs
        # duplicated that pass and dominated PR wall time. Nextest
        # stays in the scheduled tier as the alternate-runner signal.
        qa = yaml.safe_load((ROOT / ".github/workflows/qa.yml").read_text())
        condition = qa["jobs"]["nextest"].get("if", "")
        self.assertIn("github.event_name != 'pull_request'", condition)
        ci = yaml.safe_load((ROOT / ".github/workflows/ci.yml").read_text())
        build_steps = "\n".join(
            step.get("run", "") for step in ci["jobs"]["build"]["steps"]
        )
        self.assertIn("cargo test --workspace --locked", build_steps)

    @unittest.skipUnless(yaml is not None, "PyYAML is not installed")
    def test_qa_tools_skip_reinstall_and_cache_keys_ignore_workflow(self):
        # Recompiling the pinned QA tools on every PR run came from
        # two causes: cache keys hashing qa.yml itself (any workflow
        # edit busts the exact key), and install steps that reran
        # `cargo install` on every exact miss even though the binary
        # was restored by the prefix key. Version guards restore the
        # fast path without letting a stale binary through: a pin
        # bump mismatches the guard and reinstalls.
        qa = yaml.safe_load((ROOT / ".github/workflows/qa.yml").read_text())
        guarded = {
            "feature-matrix": "cargo-hack 0.6.48",
            "dependency-policy": "cargo-deny 0.22.3",
            "nextest": "cargo-nextest 0.9.152",
            "coverage": "cargo-llvm-cov 0.9.4",
            "mutants": "cargo-mutants 27.1.0",
        }
        for job_name, version in guarded.items():
            steps = qa["jobs"][job_name]["steps"]
            installs = [
                s for s in steps if "cargo install" in s.get("run", "")
            ]
            self.assertEqual(1, len(installs), job_name)
            self.assertIn(f"grep -q '{version}'", installs[0]["run"])
            self.assertNotIn("if", installs[0])
            # Guard and install must pin the same version, or a
            # half-done bump would silently keep the stale binary.
            pin = version.split()[-1]
            self.assertIn(
                pin, installs[0]["run"].split("cargo install", 1)[1]
            )
        # Cache validity must ignore this workflow file itself: no QA
        # entry in ucache.toml may fingerprint qa.yml, or any workflow
        # edit busts every entry.
        if tomllib is None:
            self.skipTest("tomllib/tomli is not installed")
        cfg = tomllib.loads((ROOT / "ucache.toml").read_text())
        for entry in cfg["cache"]:
            if entry["name"].startswith("qa-"):
                self.assertNotIn(
                    ".github/workflows/qa.yml", entry["files"], entry["name"]
                )
        # cargo-strata prints no --version, so its pin rides in the
        # qa-tool-strata entry instead: a bump changes the entry key,
        # misses, and the conditional install below it reinstalls.
        strata_entries = [
            entry for entry in cfg["cache"] if entry["name"] == "qa-tool-strata"
        ]
        self.assertEqual(1, len(strata_entries))
        self.assertIn("cargo-qa-strata-0.5.2", strata_entries[0]["key"])
        strata = qa["jobs"]["strata"]
        installs = [
            s for s in strata["steps"] if "cargo install" in s.get("run", "")
        ]
        self.assertEqual(1, len(installs))
        self.assertIn(
            "steps.ucache-tools.outputs.cache-hit", installs[0].get("if", "")
        )


class MsrvTests(unittest.TestCase):
    @unittest.skipUnless(yaml is not None, "PyYAML is not installed")
    def test_msrv_declared_in_every_crate_and_proven_in_ci(self):
        # The declared consumer MSRV must ride in every crate manifest
        # and be proven by the CI job that shares its value: a manifest
        # bump without the matching job change (or vice versa) would
        # silently drop the guarantee issue #66 established.
        if tomllib is None:
            self.skipTest("tomllib/tomli is not installed")
        workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())
        msrv = workspace["workspace"]["package"]["rust-version"]
        self.assertRegex(msrv, r"^\d+\.\d+$")
        for manifest in sorted((ROOT / "crates").glob("*/Cargo.toml")):
            package = tomllib.loads(manifest.read_text())["package"]
            self.assertEqual(
                {"workspace": True},
                package["rust-version"],
                f"{manifest} must inherit rust-version.workspace",
            )
        ci = yaml.safe_load((ROOT / ".github/workflows/ci.yml").read_text())
        job = ci["jobs"]["msrv"]
        self.assertEqual({"contents": "read"}, job["permissions"])
        self.assertIn("timeout-minutes", job)
        self.assertIn("msrv", ci["jobs"]["gate"]["needs"])
        steps = "\n".join(step.get("run", "") for step in job["steps"])
        self.assertIn(f"rustup toolchain install {msrv}", steps)
        self.assertIn(
            f"cargo +{msrv} check --workspace --all-features --locked"
            " --lib --bins",
            steps,
        )
        self.assertIn(
            f"cargo +{msrv} check -p coconsole --no-default-features"
            " --locked --lib",
            steps,
        )
        self.assertIn(
            f"cargo +{msrv} test --workspace --locked --lib", steps
        )


class ReleasePleaseTests(unittest.TestCase):
    def test_separate_release_prs_keep_root_lockfile_in_sync(self):
        # Separate release PRs must each carry the root Cargo.lock entry
        # for the crate they bump. The cargo-workspace plugin instead
        # writes the lockfile (with every candidate's version) onto only
        # the first candidate, so every separate PR fails --locked. Pin
        # the per-package extra-files contract that replaces it.
        if tomllib is None:
            self.skipTest("tomllib/tomli is not installed")
        import json

        config = json.loads(
            (ROOT / "release-please-config.json").read_text()
        )
        self.assertTrue(config["separate-pull-requests"])
        plugins = config.get("plugins", [])
        plugin_names = [
            plugin if isinstance(plugin, str) else plugin.get("type")
            for plugin in plugins
        ]
        self.assertNotIn("cargo-workspace", plugin_names)
        for path, package in config["packages"].items():
            crate_name = tomllib.loads(
                (ROOT / path / "Cargo.toml").read_text()
            )["package"]["name"]
            lock_updates = [
                entry
                for entry in package.get("extra-files", [])
                if isinstance(entry, dict)
                and entry.get("type") == "toml"
                and entry.get("path") == "/Cargo.lock"
            ]
            self.assertEqual(
                1,
                len(lock_updates),
                f"{path} must update its own /Cargo.lock entry",
            )
            # GenericToml parses values into tagged {value} objects, so
            # the name filter must compare against `.name.value`.
            self.assertIn(
                f"@.name.value=='{crate_name}'",
                lock_updates[0]["jsonpath"],
            )
            # The filter must resolve to exactly one lockfile entry:
            # zero matches would silently leave the PR failing --locked.
            lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
            self.assertEqual(
                1,
                len(
                    [
                        entry
                        for entry in lock["package"]
                        if entry["name"] == crate_name
                    ]
                ),
                crate_name,
            )

    def test_generated_changelogs_are_excluded_from_rumdl(self):
        # Release-please generates crates/*/CHANGELOG.md with double
        # blank lines (MD012). They are regenerated on every release,
        # so they are excluded from rumdl instead of edited by hand.
        if tomllib is None:
            self.skipTest("tomllib/tomli is not installed")
        rumdl = tomllib.loads((ROOT / ".rumdl.toml").read_text())
        excludes = rumdl["global"]["exclude"]
        self.assertIn("./crates/*/CHANGELOG.md", excludes)


if __name__ == "__main__":
    unittest.main()
