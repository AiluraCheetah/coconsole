"""Exercise per-case-feature macro fixture specials via isolated downstream Cargo builds.

Standard pass/fail fixtures are covered by tests/ui.rs (trybuild); this
script retains only the cases that need per-case Cargo features or
dependency spellings.
"""

from collections import Counter
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

TESTS = Path(__file__).resolve().parent
ROOT = TESTS.parents[2]
CARGO = os.environ.get("CARGO", "cargo")


def run_case(directory, target, alias, source, *, errors=None, features=None, extra_deps=""):
    directory.mkdir()
    shutil.copyfile(ROOT / "Cargo.lock", directory / "Cargo.lock")
    (directory / "main.rs").write_bytes((TESTS / "fixtures" / source).read_bytes())
    features_dep = f", features = {json.dumps(features)}" if features else ""
    (directory / "Cargo.toml").write_text(
        f"""[package]
name = "macro-fixture"
version = "0.0.0"
edition = "2024"

[[bin]]
name = "macro-fixture"
path = "main.rs"

[dependencies]
{alias} = {{ package = "coconsole", path = {json.dumps((ROOT / "crates/coconsole").as_posix())}, default-features = false{features_dep} }}
coconsole-macro-probe = {{ path = {json.dumps((TESTS / "fixtures/probe").as_posix())} }}
{extra_deps}
""",
        encoding="utf-8",
    )
    command = [CARGO, "check" if errors else "run", "--offline", "--target-dir", str(target)]
    if errors:
        command.append("--message-format=json")
    result = subprocess.run(command, cwd=directory, capture_output=True, text=True, check=False)
    if not errors and result.returncode == 0:
        return
    if errors and result.returncode != 0:
        diagnostics = [
            msg["message"]
            for line in result.stdout.splitlines()
            if line.startswith("{")
            and (msg := json.loads(line)).get("reason") == "compiler-message"
            and msg["message"]["level"] == "error"
        ]
        observed = []
        data = (directory / "main.rs").read_bytes()
        for error in diagnostics:
            primary = [span for span in error["spans"] if span["is_primary"]]
            if len(primary) != 1:
                continue
            span = primary[0]
            # Const evaluation reports its primary span inside core's panic
            # macro; follow expansion spans to the actual declaration.
            while Path(span["file_name"]).name != "main.rs" and span.get("expansion"):
                span = span["expansion"]["span"]
            if Path(span["file_name"]).name == "main.rs":
                observed.append((
                    error["message"],
                    span["line_start"],
                    data[span["byte_start"]:span["byte_end"]],
                ))
        if len(diagnostics) == len(errors) and Counter(observed) == Counter(errors):
            return
    raise SystemExit(f"{directory.name} did not match expectations:\n{result.stdout}\n{result.stderr}")


# Standard pass/fail cases live in tests/ui.rs (trybuild snapshots).
# Only the per-case-feature specials below remain in this harness.


def main():
    with tempfile.TemporaryDirectory(prefix="coconsole-macros-") as work:
        work = Path(work)
        # The same expansion must compile under either Cargo spelling.
        for alias in ("coconsole", "renamed"):
            run_case(work / alias, work / "target", alias, "consumer.rs")
        # The probe-dependent signature case stays here: the probe crate
        # must not become a workspace member via a dev-dependency.
        run_case(work / "signature", work / "target", "renamed", "signature.rs")
        # Feature/dependency specials stay explicit.
        serde_dep = 'serde_core = "1"\n'
        run_case(
            work / "output-derive-json", work / "target", "renamed_facade",
            "output-derive-json.rs", features=["json"], extra_deps=serde_dep,
        )
        # A JSON-opted type without the facade `json` feature fails loudly.
        run_case(
            work / "output-derive-json-off", work / "target", "renamed_facade",
            "output-derive-json.rs", extra_deps=serde_dep,
            errors={
                ("cannot find function `serialize_json` in module `::renamed_facade::__internal`", 5, b"Status"),
            },
        )
        run_case(
            work / "invalid-output-derive", work / "target", "renamed_facade",
            "invalid-output-derive.rs", features=["json"], extra_deps=serde_dep,
            errors={
                ("unknown coconsole option; use `json`", 4, b"bogus"),
                ("duplicate coconsole option `json`", 14, b"json"),
                ("coconsole option `json` needs a boolean value; use bare `json` or `json = true`", 24, b'"yes"'),
                ("coconsole attribute needs an option; use #[coconsole(json)]", 34, b"coconsole()"),
                ("duplicate #[coconsole] attribute; keep only one", 45, b"coconsole(json)"),
                ("`NoDisplay` doesn't implement `std::fmt::Display`", 55, b"NoDisplay"),
                ("the trait bound `JsonWithoutSerialize: serde::Serialize` is not satisfied", 59, b"JsonWithoutSerialize"),
            },
        )
        # The Config derive resolves a renamed coconsole-config alias (#99).
        config_dep = (
            'renamed_config = { package = "coconsole-config", path = '
            + json.dumps((ROOT / "crates/coconsole-config").as_posix())
            + ', features = ["validation"] }\n'
        )
        run_case(
            work / "config-derive-renamed", work / "target", "coconsole",
            "config-derive-renamed.rs", extra_deps=config_dep,
        )
        # Declarative validation on command inputs (renamed aliases both sides).
        validation_dep = (
            'renamed_validation = { package = "coconsole-validation", path = '
            + json.dumps((ROOT / "crates/coconsole-validation").as_posix())
            + " }\n"
        )
        run_case(
            work / "command-validation", work / "target", "renamed_facade",
            "command-validation.rs", extra_deps=validation_dep,
        )
        # app! generates build/build_sync/run entry points; the
        # multithread flavor needs the facade tokio features.
        run_case(
            work / "app", work / "target", "renamed_facade", "app.rs",
            features=["tokio-multithread"],
        )
    print("PASS: facade, signatures, descriptors, public command attribute, and diagnostics.")


if __name__ == "__main__":
    main()
