"""Exercise the private macro helpers via isolated downstream Cargo builds."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

TESTS = Path(__file__).resolve().parent
ROOT = TESTS.parents[2]
CARGO = os.environ.get("CARGO", "cargo")


def run_case(directory, target, alias, source, *, invalid=False):
    directory.mkdir()
    shutil.copyfile(ROOT / "Cargo.lock", directory / "Cargo.lock")
    (directory / "main.rs").write_bytes((TESTS / "fixtures" / source).read_bytes())
    (directory / "Cargo.toml").write_text(
        f"""[package]
name = "macro-fixture"
version = "0.0.0"
edition = "2024"

[[bin]]
name = "macro-fixture"
path = "main.rs"

[dependencies]
{alias} = {{ package = "coconsole", path = {json.dumps((ROOT / "crates/coconsole").as_posix())}, default-features = false }}
coconsole-macro-probe = {{ path = {json.dumps((TESTS / "fixtures/probe").as_posix())} }}
""",
        encoding="utf-8",
    )
    command = [CARGO, "check" if invalid else "run", "--offline", "--target-dir", str(target)]
    if invalid:
        command.append("--message-format=json")
    result = subprocess.run(command, cwd=directory, capture_output=True, text=True, check=False)
    if not invalid and result.returncode == 0:
        return
    if invalid and result.returncode != 0:
        diagnostics = [
            msg["message"]
            for line in result.stdout.splitlines()
            if line.startswith("{")
            and (msg := json.loads(line)).get("reason") == "compiler-message"
            and msg["message"]["level"] == "error"
        ]
        if len(diagnostics) == 1 and diagnostics[0]["message"] == "unsupported probe option":
            primary = [span for span in diagnostics[0]["spans"] if span["is_primary"]]
            file = (directory / "main.rs").read_bytes()
            if (
                len(primary) == 1
                and Path(primary[0]["file_name"]).name == "main.rs"
                and primary[0]["line_start"] == 3
                and file[primary[0]["byte_start"]:primary[0]["byte_end"]] == b'rejected = "value"'
            ):
                return
    raise SystemExit(f"{directory.name} did not match expectations:\n{result.stdout}\n{result.stderr}")


def main():
    with tempfile.TemporaryDirectory(prefix="coconsole-macros-") as work:
        work = Path(work)
        for alias in ("coconsole", "renamed"):
            run_case(work / alias, work / "target", alias, "consumer.rs")
        run_case(work / "invalid", work / "target", "renamed", "unsupported.rs", invalid=True)
    print("PASS: canonical and aliased facade paths; unsupported option points to its source.")


if __name__ == "__main__":
    main()
