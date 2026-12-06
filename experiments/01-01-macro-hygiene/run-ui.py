"""Check isolated compilation fixtures and diagnostic spans on the pinned Rust toolchain."""

import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

EXPERIMENT = Path(__file__).resolve().parent
CASES = {
    "generic": ("generic.rs", "generic handlers are not supported", None, False),
    "borrowed": ("borrowed.rs", "borrowed parameters are not supported", None, False),
    "destructuring": ("destructuring.rs", "expected a plain parameter identifier", None, False),
    "unsafe-handler": ("unsafe-handler.rs", "unsafe handlers are not supported", None, False),
    "cfg-disabled": ("cfg-disabled.rs", None, "E0433", False),
    "cfg-attr-disabled": ("cfg-attr-disabled.rs", None, "E0433", False),
    "private": ("private.rs", None, "E0603", False),
    "collision": ("collision.rs", None, "E0428", False),
    "relative-path": ("relative-path.rs", None, "E0425", False),
    "fixed-canonical": ("path-control.rs", None, None, True),
    "fixed-renamed": ("path-control.rs", None, "E0433", False),
    "cargo-aware-renamed": ("path-aware.rs", None, None, False),
}


def run_case(workspace, toolchain, case, baseline):
    filename, message, error_code, canonical = CASES[case]
    fixture = (EXPERIMENT / "ui" / filename).read_text(encoding="utf-8")
    alias = "coconsole-poc-runtime" if canonical else "coco_alias"
    fixture = fixture.replace("RUNTIME_IMPORT", alias.replace("-", "_"))
    (workspace / "consumer" / "Cargo.toml").write_text(
        baseline.replace("coco_alias =", f"{alias} ="), encoding="utf-8"
    )
    (workspace / "consumer" / "src" / "lib.rs").write_text(fixture, encoding="utf-8")
    result = subprocess.run(
        ["cargo", f"+{toolchain}", "check", "--locked", "--offline",
         "-p", "coconsole-poc-consumer", "--message-format=json"],
        cwd=workspace, text=True, capture_output=True, check=False,
    )
    wanted_failure = bool(message or error_code)
    if not wanted_failure:
        if result.returncode != 0:
            raise AssertionError(f"{case}: expected compile-pass\n{result.stdout}\n{result.stderr}")
        print(f"PASS {case}: compiled")
        return

    expected_line = next(i for i, line in enumerate(fixture.splitlines(), 1) if "// primary" in line)
    errors = []
    for line in result.stdout.splitlines():
        event = json.loads(line)
        if event.get("reason") == "compiler-message" and event["message"]["level"] == "error":
            errors.append(event["message"])
    for diagnostic in errors:
        if error_code and (diagnostic.get("code") or {}).get("code") != error_code:
            continue
        if message and message not in diagnostic["message"]:
            continue
        primary = [
            span for span in diagnostic["spans"]
            if span["is_primary"] and span["file_name"].replace("\\", "/").endswith("consumer/src/lib.rs")
            and span["line_start"] == expected_line
        ]
        if result.returncode and primary:
            kind = error_code or "macro diagnostic"
            print(f"PASS {case}: {kind}: {diagnostic['message']} ({filename}:{expected_line})")
            return
    notes = "\n".join(d.get("rendered") or d["message"] for d in errors)
    raise AssertionError(f"{case}: expected error at line {expected_line}\n{notes}\n{result.stderr}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--case", choices=CASES, action="append", help="repeat to select specific cases")
    options = parser.parse_args()
    toolchain = subprocess.check_output(
        ["rustup", "show", "active-toolchain"], cwd=EXPERIMENT, text=True
    ).split()[0]
    with tempfile.TemporaryDirectory(prefix="coconsole-macro-ui-") as temporary:
        workspace = Path(temporary)
        for package in ("consumer", "macros", "runtime"):
            shutil.copytree(EXPERIMENT / package, workspace / package)
        for filename in ("Cargo.toml", "Cargo.lock"):
            shutil.copy2(EXPERIMENT / filename, workspace)
        baseline = (workspace / "consumer" / "Cargo.toml").read_text(encoding="utf-8")
        for case in options.case or CASES:
            run_case(workspace, toolchain, case, baseline)


if __name__ == "__main__":
    main()
